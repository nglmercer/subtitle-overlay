use crate::{
    config::Config,
    display::Display,
    engine::{Event, Session},
    form::Form,
    models,
    tray::Indicator,
};
use anyhow::{ensure, Result};
use gtk::{glib, prelude::*, Box as Panel, Orientation::*};
use ksni::blocking::TrayMethods;
use std::{
    cell::Cell,
    fs,
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};

#[derive(Clone, Copy)]
pub enum Action {
    Open,
    Toggle,
    Preview,
    Save,
    Reload,
    Install,
    Exit,
    Offline,
    Online,
}
struct Meter {
    panel: Panel,
    label: gtk::Label,
    bar: gtk::ProgressBar,
    busy: bool,
}
impl Meter {
    fn new(name: &str) -> Self {
        let panel = Panel::new(Vertical, 6);
        panel.add_css_class("meter");
        panel.append(
            &gtk::Label::builder()
                .label(name)
                .xalign(0.)
                .css_classes(["heading"])
                .build(),
        );
        let label = gtk::Label::builder()
            .label("En espera")
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .max_width_chars(28)
            .build();
        let bar = gtk::ProgressBar::new();
        bar.set_pulse_step(0.06);
        panel.append(&label);
        panel.append(&bar);
        Self {
            panel,
            label,
            bar,
            busy: false,
        }
    }
    fn set(&mut self, msg: &str, p: Option<f64>) {
        self.label.set_text(msg);
        self.label.set_tooltip_text(Some(msg));
        self.busy = p.is_none();
        if let Some(f) = p {
            self.bar.set_fraction(f)
        } else {
            self.bar.pulse()
        }
    }
}
struct State {
    path: PathBuf,
    cfg: Config,
    previous: String,
    form: Form,
    session: Option<Session>,
    screen: Display,
    status: gtk::Label,
    start: gtk::Button,
    preview: gtk::Button,
    install: gtk::Button,
    original: gtk::Label,
    translated: gtk::Label,
    meters: [Meter; 2],
    tray: Option<ksni::blocking::Handle<Indicator>>,
    available: Rc<Cell<bool>>,
    downloads: Option<mpsc::Receiver<Event>>,
}
impl State {
    fn stop(&mut self) {
        self.session = None;
        self.screen = Display::default();
        self.start.set_label("Iniciar micrófono");
        self.start.remove_css_class("destructive-action");
        self.preview.set_sensitive(true);
        self.install.set_sensitive(true);
        if let Some(tray) = &self.tray {
            tray.update(|i| i.active = false);
        }
        for meter in &mut self.meters {
            meter.set("En espera", Some(0.))
        }
        self.status.set_text("Micrófono apagado");
    }
    fn apply(&mut self, cfg: Config) -> Result<()> {
        let active = self.session.is_some();
        if active {
            self.screen.apply(&cfg, cfg.backend != self.cfg.backend)?;
            if self.cfg.needs_restart(&cfg) {
                let next = Display::new(&cfg)?;
                self.session = None;
                self.screen = next;
                self.session = Some(Session::start(cfg.clone(), None));
            }
        }
        if !active && self.screen.latest(&self.cfg).is_some() {
            self.screen.preview(&cfg)?;
        }
        self.cfg = cfg;
        self.status.set_text(if active {
            "Cambios aplicados · micrófono activo"
        } else {
            "Cambios aplicados · micrófono apagado"
        });
        Ok(())
    }
    fn reload(&mut self, force: bool) -> Result<()> {
        let raw = match fs::read_to_string(&self.path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        if !force && raw == self.previous {
            return Ok(());
        }
        self.previous = raw;
        let next = Config::parse(&self.previous)?;
        self.apply(next)?;
        self.form.load(&self.cfg);
        Ok(())
    }
    fn action(&mut self, action: Action, window: &gtk::ApplicationWindow) -> Result<()> {
        match action {
            Action::Online => self.available.set(true),
            Action::Offline => {
                self.available.set(false);
                window.present();
            }
            Action::Exit => {
                self.stop();
                window.application().unwrap().quit();
            }
            Action::Open => window.present(),
            Action::Save => {
                let cfg = self.form.read()?;
                cfg.save(&self.path)?;
                self.previous = fs::read_to_string(&self.path)?;
                self.apply(cfg)?;
                self.status.set_text(if self.session.is_some() {
                    "Guardado · micrófono activo"
                } else {
                    "Ajustes guardados · micrófono apagado"
                });
            }
            Action::Reload => {
                if self.path.exists() {
                    self.reload(true)?
                } else {
                    self.form.load(&self.cfg);
                }
            }
            Action::Toggle if self.session.is_some() => self.stop(),
            Action::Toggle => {
                ensure!(self.downloads.is_none(), "Espera a que termine la descarga");
                let cfg = self.form.read()?;
                self.screen = Display::new(&cfg)?;
                self.session = Some(Session::start(cfg.clone(), None));
                self.cfg = cfg;
                self.start.set_label("Detener micrófono");
                self.start.add_css_class("destructive-action");
                self.preview.set_sensitive(false);
                self.install.set_sensitive(false);
                self.status.set_text("Iniciando captura local…");
                if let Some(tray) = &self.tray {
                    tray.update(|i| i.active = true);
                }
            }
            Action::Preview => {
                ensure!(
                    self.session.is_none(),
                    "Detén la captura para usar la vista previa"
                );
                self.screen.preview(&self.form.read()?)?;
                self.status.set_text("Vista previa · micrófono apagado");
            }
            Action::Install => {
                ensure!(
                    self.session.is_none() && self.downloads.is_none(),
                    "Operación en curso"
                );
                let cfg = self.form.read()?;
                let (tx, rx) = mpsc::channel();
                self.downloads = Some(rx);
                self.install.set_sensitive(false);
                self.start.set_sensitive(false);
                self.status
                    .set_text("Verificando archivos locales y descargando los que falten…");
                thread::spawn(move || {
                    let result = models::prepare(&cfg, true, |speech, fraction, name| {
                        let _ = tx.send(Event::Progress(
                            speech,
                            format!("{:.0}% · {name}", fraction * 100.),
                            Some(fraction),
                        ));
                    });
                    let _ = tx.send(Event::End(result));
                });
            }
        }
        Ok(())
    }
    fn sample(&self) {
        let (original, translation) = if self.session.is_some() {
            self.screen
                .latest(&self.cfg)
                .unwrap_or(("Escuchando…", None))
        } else {
            ("Buenos días a todos.", Some("Good morning, everyone."))
        };
        let second = if self.cfg.mode == "original" {
            None
        } else {
            translation
        };
        let first = if self.cfg.mode == "translation" {
            second.unwrap_or(original)
        } else {
            original
        };
        let text = if self.cfg.mode == "translation" {
            ""
        } else {
            second.unwrap_or_default()
        };
        if self.original.text() != first {
            self.original.set_text(first);
        }
        if self.translated.text() != text {
            self.translated.set_text(text);
        }
    }
    fn poll(&mut self) -> Result<()> {
        for m in &self.meters {
            if m.busy {
                m.bar.pulse()
            }
        }
        loop {
            let event = if let Some(rx) = &self.downloads {
                rx.try_recv()
            } else if let Some(session) = &self.session {
                session.rx.try_recv()
            } else {
                break;
            };
            let event = match event {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => Event::End(Err(anyhow::anyhow!("Proceso interrumpido"))),
            };
            match event {
                Event::Progress(voice, s, p) => {
                    self.meters[usize::from(!voice)].set(&s, p);
                    if voice && s == "Escuchando" {
                        self.status
                            .set_text("Micrófono activo · procesamiento local")
                    }
                }
                Event::End(r) => {
                    if self.downloads.take().is_some() {
                        self.install.set_sensitive(true);
                        self.start.set_sensitive(true);
                        self.status.set_text("Modelos verificados");
                        for m in &mut self.meters {
                            m.busy = false;
                        }
                    } else {
                        self.stop();
                    }
                    r?;
                    break;
                }
                _ => self.screen.update(&self.cfg, &event)?,
            }
        }
        Ok(())
    }
}
fn button(label: &str, tx: &Sender<Action>, action: Action) -> gtk::Button {
    let b = gtk::Button::with_label(label);
    let tx = tx.clone();
    b.connect_clicked(move |_| {
        let _ = tx.send(action);
    });
    b
}
fn window(app: &gtk::Application, path: PathBuf) {
    let (tx, rx) = mpsc::channel();
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("Subtítulos en vivo")
        .default_width(650)
        .default_height(660)
        .build();
    let style = gtk::CssProvider::new();
    style.load_from_data(include_str!("desktop.css"));
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&window),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let root = Panel::new(Vertical, 14);
    root.add_css_class("captions");
    let header = Panel::new(Horizontal, 12);
    let title = gtk::Label::builder()
        .label("Subtítulos en vivo")
        .xalign(0.)
        .hexpand(true)
        .css_classes(["headline"])
        .build();
    let start = button("Iniciar micrófono", &tx, Action::Toggle);
    start.add_css_class("suggested-action");
    header.append(&title);
    header.append(&start);
    root.append(&header);
    let sample = Panel::new(Vertical, 3);
    sample.add_css_class("sample");
    let line = || {
        gtk::Label::builder()
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(48)
            .build()
    };
    let original = line();
    let translated = line();
    translated.add_css_class("translated");
    sample.append(&original);
    sample.append(&translated);
    root.append(&sample);
    let engines = Panel::new(Horizontal, 12);
    engines.set_homogeneous(true);
    let meters = [
        Meter::new("Voz  ·  Fluid Speech"),
        Meter::new("Traducción  ·  ES ↔ EN"),
    ];
    for meter in &meters {
        engines.append(&meter.panel);
    }
    root.append(&engines);
    let form = Form::build();
    let mut outputs = vec!["all".to_owned()];
    if let Ok(overlay) = Config::default().overlay() {
        outputs.extend(overlay.outputs().into_iter().map(|m| m.name));
    }
    form.choices("monitor", &outputs);
    let (sources_tx, sources) = mpsc::channel();
    thread::spawn(move || {
        let _ = sources_tx.send(crate::audio::sources());
    });
    root.append(&form.widget);
    let status = gtk::Label::builder()
        .label("Micrófono apagado")
        .xalign(0.)
        .wrap(true)
        .hexpand(true)
        .vexpand(true)
        .valign(gtk::Align::End)
        .max_width_chars(65)
        .build();
    status.set_tooltip_text(Some(&path.display().to_string()));
    root.append(&status);
    let actions = Panel::new(Horizontal, 8);
    let install = button("Preparar modelos", &tx, Action::Install);
    let preview = button("Vista previa", &tx, Action::Preview);
    let save = button("Guardar", &tx, Action::Save);
    save.add_css_class("suggested-action");
    let reload = button("Revertir", &tx, Action::Reload);
    let space = Panel::new(Horizontal, 0);
    space.set_hexpand(true);
    for b in [&install, &preview] {
        actions.append(b);
    }
    actions.append(&space);
    actions.append(&reload);
    actions.append(&save);
    root.append(&actions);
    let scroller = gtk::ScrolledWindow::builder()
        .child(&root)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .build();
    window.set_child(Some(&scroller));
    let tray = Indicator {
        active: false,
        tx: tx.clone(),
    }
    .spawn()
    .ok();
    let available = Rc::new(Cell::new(tray.is_some()));
    let has_tray = available.clone();
    window.connect_close_request(move |w| {
        if has_tray.get() {
            w.hide();
            glib::Propagation::Stop
        } else {
            glib::Propagation::Proceed
        }
    });
    for (name, key, action) in [
        ("preview", "<Alt>p", Action::Preview),
        ("save", "<Control>s", Action::Save),
        ("exit", "<Control>q", Action::Exit),
    ] {
        let a = gtk::gio::SimpleAction::new(name, None);
        let tx = tx.clone();
        a.connect_activate(move |_, _| {
            let _ = tx.send(action);
        });
        window.add_action(&a);
        app.set_accels_for_action(&format!("win.{name}"), &[key]);
    }
    let mut state = State {
        original,
        translated,
        cfg: Config::default(),
        path,
        previous: String::new(),
        form,
        session: None,
        screen: Display::default(),
        status,
        start,
        preview,
        install,
        meters,
        tray,
        available,
        downloads: None,
    };
    state.form.load(&state.cfg);
    if let Err(e) = state.reload(true) {
        state
            .status
            .set_text(&format!("Configuración inválida · {e}"));
    }
    state.sample();
    window.present();
    let mut tick = 0;
    glib::timeout_add_local(Duration::from_millis(80), move || {
        if window.application().is_none() {
            return glib::ControlFlow::Break;
        }
        if let Ok(list) = sources.try_recv() {
            state.form.choices("mic", &list)
        }
        for action in rx.try_iter() {
            if let Err(e) = state.action(action, &window) {
                state.status.set_text(&format!("{e:#}"));
            }
        }
        tick += 1;
        if tick == 6 {
            tick = 0;
            if let Err(e) = state.reload(false) {
                state
                    .status
                    .set_text(&format!("Se mantienen los ajustes anteriores · {e}"));
            }
            if state.tray.as_ref().is_some_and(|t| t.is_closed()) && state.available.replace(false)
            {
                window.present();
            }
        }
        if let Err(e) = state.poll() {
            state.status.set_text(&format!("{e:#}"));
        }
        state.sample();
        glib::ControlFlow::Continue
    });
}
pub fn launch(path: PathBuf) -> Result<()> {
    let app = gtk::Application::builder()
        .application_id("io.github.nglmercer.SubtitleOverlay")
        .build();
    app.connect_activate(move |app| {
        if let Some(w) = app.windows().first() {
            w.present()
        } else {
            window(app, path.clone());
        }
    });
    ensure!(
        app.run_with_args(&["live-captions"]) == glib::ExitCode::SUCCESS,
        "No se pudo iniciar GTK"
    );
    Ok(())
}
