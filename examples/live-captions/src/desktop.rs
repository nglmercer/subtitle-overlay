mod guide;
mod panel;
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
use panel::Dashboard;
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
    Guide,
    Setup,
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
    fn new(name: &str, tag: &str, icon: &str) -> Self {
        let panel = Panel::new(Vertical, 6);
        panel.add_css_class("meter");
        let title = Panel::new(Horizontal, 8);
        let image = gtk::Image::from_icon_name(icon);
        image.add_css_class("accent");
        title.append(&image);
        title.append(
            &gtk::Label::builder()
                .label(name)
                .xalign(0.)
                .hexpand(true)
                .css_classes(["heading"])
                .build(),
        );
        title.append(
            &gtk::Label::builder()
                .label(tag)
                .css_classes(["tag"])
                .build(),
        );
        panel.append(&title);
        let label = gtk::Label::builder()
            .label("En espera")
            .xalign(0.)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .max_width_chars(35)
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
    retiring: Vec<Session>,
    exiting: Option<std::time::Instant>,
    screen: Display,
    view: Dashboard,
    setup: Option<Config>,
    redraw: bool,
    had_caption: bool,
    speech_backend: &'static str,
    tray: Option<ksni::blocking::Handle<Indicator>>,
    available: Rc<Cell<bool>>,
    downloads: Option<mpsc::Receiver<Event>>,
}
impl State {
    fn retire(&mut self) {
        if let Some(session) = self.session.take() {
            session.cancel();
            self.retiring.push(session);
        }
    }
    fn stop(&mut self) {
        self.redraw = true;
        self.retire();
        self.view.guide.prepare.set_sensitive(true);
        self.view.caption_state.set_text("VISTA PREVIA");
        self.screen = Display::default();
        self.view.start.set_label("Iniciar micrófono");
        self.view.start.remove_css_class("destructive-action");
        if self.view.guiding() {
            self.view.show_guide(&self.cfg, true);
        }
        self.view.preview.set_sensitive(true);
        self.view.install.set_sensitive(true);
        if let Some(tray) = &self.tray {
            tray.update(|i| i.active = false);
        }
        for meter in &mut self.view.meters {
            meter.set("En espera", Some(0.))
        }
        self.view.status.set_text("Micrófono apagado");
    }
    fn apply(&mut self, cfg: Config) -> Result<()> {
        self.redraw = true;
        let active = self.session.is_some();
        if active {
            if self.cfg.needs_restart(&cfg) {
                crate::models::available(&cfg.models)?;

                let next = Display::new(&cfg)?;
                self.retire();
                self.screen = next;
                self.session = Some(Session::start(cfg.clone(), None));
            } else {
                self.screen.apply(&cfg, cfg.backend != self.cfg.backend)?;
                if let Some(session) = &self.session {
                    session.update(&cfg);
                }
            }
        }
        if !active && self.screen.latest(&self.cfg).is_some() {
            self.screen.apply(&cfg, cfg.backend != self.cfg.backend)?;
        }
        self.form.partial_controls(&cfg);
        if self.view.guiding() {
            self.view.guide.refresh(&cfg);
        }
        self.cfg = cfg;
        self.view.status.set_text(if active {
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
        let next = match Config::parse(&raw) {
            Ok(c) => c,
            Err(e) => {
                self.previous = raw;
                return Err(e);
            }
        };
        if self.cfg != next {
            self.apply(next)?;
        }
        self.previous = raw;
        self.form.load(&self.cfg);
        Ok(())
    }
    fn action(&mut self, action: Action, window: &gtk::ApplicationWindow) -> Result<()> {
        if self.downloads.is_some()
            && !matches!(
                action,
                Action::Exit | Action::Open | Action::Online | Action::Offline | Action::Preview
            )
        {
            return Ok(());
        }
        self.redraw = true;
        match action {
            Action::Guide => self.view.show_guide(&self.cfg, !self.view.guiding()),
            Action::Online => self.available.set(true),
            Action::Offline => {
                self.available.set(false);
                window.present();
            }
            Action::Exit => {
                self.stop();
                self.exiting = Some(std::time::Instant::now());
                window.hide();
            }
            Action::Open => window.present(),
            Action::Save => {
                let cfg = self.form.read()?;
                if self.cfg != cfg {
                    self.apply(cfg)?;
                }
                self.cfg.save(&self.path)?;
                self.previous = toml::to_string_pretty(&self.cfg)?;
                self.form.reset();
                self.view.status.set_text(if self.session.is_some() {
                    "Guardado · micrófono activo"
                } else {
                    "Ajustes guardados · micrófono apagado"
                });
            }
            Action::Reload => {
                if self.path.exists() {
                    self.reload(true)?
                } else {
                    self.apply(Config::default())?;
                    self.form.load(&self.cfg);
                }
            }
            Action::Toggle if self.session.is_some() => self.stop(),
            Action::Toggle => {
                ensure!(self.downloads.is_none(), "Espera a que termine la descarga");
                let cfg = self.form.read()?;
                self.screen = Display::new(&cfg)?;
                self.form.reset();
                self.session = Some(Session::start(cfg.clone(), None));
                self.form.partial_controls(&cfg);
                self.cfg = cfg;
                self.view.show_guide(&self.cfg, false);
                self.view.caption_state.set_text("INICIANDO");
                self.view.guide.prepare.set_sensitive(false);
                self.view.start.set_label("Detener micrófono");
                self.view.start.add_css_class("destructive-action");
                self.view.preview.set_sensitive(false);
                self.view.install.set_sensitive(false);
                self.view.status.set_text("Iniciando captura local…");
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
                self.view
                    .status
                    .set_text("Vista previa · micrófono apagado");
            }
            Action::Setup | Action::Install => {
                ensure!(
                    self.session.is_none() && self.downloads.is_none(),
                    "Operación en curso"
                );
                let cfg = self.form.read()?;
                let (tx, rx) = mpsc::channel();
                self.downloads = Some(rx);
                self.setup = matches!(action, Action::Setup).then(|| cfg.clone());
                self.view.downloading(true);
                self.form.widget.set_sensitive(false);
                if self.view.guiding() {
                    self.form.widget.set_visible(false);
                }
                if cfg.mode == "original" {
                    self.view.meters[1].set("Solo original", Some(0.));
                }
                self.view
                    .status
                    .set_text("Verificando archivos locales y descargando los que falten…");
                thread::spawn(move || {
                    let mut last = None;
                    let result = crate::translate::runtime().and_then(|_| {
                        models::prepare(&cfg, true, |speech, fraction, name| {
                            let percent = (fraction * 100.) as u32;
                            if last == Some((speech, percent)) && fraction < 1. {
                                return;
                            }
                            last = Some((speech, percent));
                            let _ = tx.send(Event::Progress(
                                speech,
                                format!("{:.0}% · {name}", fraction * 100.),
                                Some(fraction),
                            ));
                        })
                    });
                    let _ = tx.send(Event::End(result));
                });
            }
        }
        Ok(())
    }
    fn edit(&mut self) -> Result<()> {
        let next = self.form.read()?;
        if next != self.cfg {
            self.apply(next)?;
            self.view
                .status
                .set_text("Cambios en vivo · pulsa Guardar para conservarlos");
        }
        Ok(())
    }
    fn sample(&mut self) {
        let has_caption = self.session.is_some() && self.screen.latest(&self.cfg).is_some();
        if !self.redraw && self.had_caption == has_caption {
            return;
        }
        self.redraw = false;
        self.had_caption = has_caption;
        self.view
            .wave
            .set_opacity(if has_caption { 0.2 } else { 1. });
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
        self.view.translated.set_visible(!text.is_empty());
        let source_color = if self.cfg.mode == "translation" && second.is_some() {
            &self.cfg.translation_color
        } else {
            &self.cfg.foreground
        };
        let size = (self.cfg.font_size * 0.60).clamp(12., 28.);
        for (label, line, color, px) in [
            (&self.view.original, first, source_color, size),
            (
                &self.view.translated,
                text,
                &self.cfg.translation_color,
                size * 0.9,
            ),
        ] {
            let markup = format!(
                r#"<span foreground="{}" size="{}" font_family="{}">{}</span>"#,
                color,
                (px * 768.) as i32,
                glib::markup_escape_text(if self.cfg.family.is_empty() {
                    "Sans"
                } else {
                    &self.cfg.family
                }),
                glib::markup_escape_text(line)
            );
            if label.label() != markup {
                label.set_markup(&markup);
            }
        }
    }
    fn poll(&mut self) -> Result<()> {
        for m in &self.view.meters {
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
                    if voice && s == "Escuchando" {
                        self.view.meters[0]
                            .set(&format!("{} · Escuchando", self.speech_backend), Some(1.));
                    } else {
                        self.view.meters[usize::from(!voice)].set(&s, p);
                    }
                    if voice && s.starts_with("Fluid Vulkan") {
                        self.speech_backend = "Vulkan";
                    } else if voice && s.starts_with("Fluid CPU") {
                        self.speech_backend = "CPU";
                    }
                    if voice && s.starts_with("Vulkan falló") {
                        self.view
                            .status
                            .set_text("Vulkan no está disponible · preparando CPU");
                    }
                    if voice && s == "Escuchando" {
                        self.view.caption_state.set_text("EN VIVO");
                        self.view
                            .status
                            .set_text("Micrófono activo · procesamiento local")
                    }
                }
                Event::End(r) => {
                    if self.downloads.take().is_some() {
                        self.view.downloading(false);
                        self.form.widget.set_visible(true);
                        self.form.widget.set_sensitive(true);
                        let setup = self.setup.take();
                        for m in &mut self.view.meters {
                            m.busy = false;
                        }
                        r?;
                        if let Some(cfg) = setup {
                            let disk = fs::read_to_string(&self.path).or_else(|e| {
                                if e.kind() == std::io::ErrorKind::NotFound {
                                    Ok(String::new())
                                } else {
                                    Err(e)
                                }
                            })?;
                            ensure!(disk == self.previous, "El perfil cambió durante la preparación. Revisa los ajustes antes de guardar.");
                            cfg.save(&self.path)?;
                            self.previous = toml::to_string_pretty(&cfg)?;
                            self.cfg = cfg;
                            self.redraw = true;
                            self.form.load(&self.cfg);
                            self.view.show_guide(&self.cfg, false);
                            self.view
                                .status
                                .set_text("Todo listo · pulsa Iniciar micrófono cuando quieras");
                        } else {
                            self.view.status.set_text("Modelos verificados");
                        }
                        break;
                    } else {
                        self.stop();
                    }
                    r?;
                    break;
                }
                _ => {
                    self.screen.update(&self.cfg, &event)?;
                    self.redraw = true;
                }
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
        .default_width(790)
        .default_height(768)
        .build();
    let style = gtk::CssProvider::new();
    style.load_from_data(include_str!("desktop.css"));
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&window),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let form = Form::build();
    let view = Dashboard::build(&window, &path, &form, &tx);
    let mut outputs = vec!["all".to_owned()];
    if let Ok(overlay) = Config::default().overlay() {
        outputs.extend(overlay.outputs().into_iter().map(|m| m.name));
    }
    form.choices("monitor", &outputs);
    let (sources_tx, sources) = mpsc::channel();
    thread::spawn(move || {
        let _ = sources_tx.send(crate::audio::sources());
    });
    let tray = Indicator {
        active: false,
        tx: tx.clone(),
    }
    .spawn()
    .ok();
    let available = Rc::new(Cell::new(tray.is_some()));
    let has_tray = available.clone();
    let closing = tx.clone();
    window.connect_close_request(move |w| {
        if has_tray.get() {
            w.hide();
            glib::Propagation::Stop
        } else {
            let _ = closing.send(Action::Exit);
            glib::Propagation::Stop
        }
    });
    for (name, key, action) in [
        ("guide", "F1", Action::Guide),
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
        view,
        setup: None,
        redraw: true,
        had_caption: false,
        speech_backend: "Fluid",
        cfg: Config::default(),
        path,
        previous: String::new(),
        form,
        session: None,
        retiring: Vec::new(),
        exiting: None,
        screen: Display::default(),
        tray,
        available,
        downloads: None,
    };
    state.form.load(&state.cfg);
    if let Err(e) = state.reload(true) {
        state
            .view
            .status
            .set_text(&format!("Configuración inválida · {e}"));
    }
    state.view.show_guide(
        &state.cfg,
        !state.path.exists() || models::pending_bytes(&state.cfg) > 0,
    );
    state.sample();
    window.present();
    let mut tick = 0;
    glib::timeout_add_local(Duration::from_millis(40), move || {
        if window.application().is_none() {
            return glib::ControlFlow::Break;
        }
        if let Ok(list) = sources.try_recv() {
            state.form.choices("mic", &list)
        }
        state.retiring.retain(|s| !s.finished());
        for action in rx.try_iter() {
            if state.exiting.is_some() {
                break;
            }
            if let Err(e) = state.action(action, &window) {
                state.view.status.set_text(&format!("{e:#}"));
            }
        }
        if let Some(since) = state.exiting {
            // Avoid unloading ORT mid-inference. Stay responsive even if the
            // audio server stalls during shutdown.
            if state.retiring.is_empty() || since.elapsed() >= Duration::from_secs(5) {
                window.application().unwrap().quit();
                return glib::ControlFlow::Break;
            }
            return glib::ControlFlow::Continue;
        }
        tick += 1;
        if tick == 6 {
            tick = 0;
            if state.downloads.is_none() {
                if let Err(e) = state.reload(false) {
                    state
                        .view
                        .status
                        .set_text(&format!("Se mantienen los ajustes anteriores · {e}"));
                }
            }
            if state.tray.as_ref().is_some_and(|t| t.is_closed()) && state.available.replace(false)
            {
                window.present();
            }
        }
        if state.form.pending() {
            if let Err(e) = state.edit() {
                state
                    .view
                    .status
                    .set_text(&format!("Revisa el ajuste · {e:#}"));
            }
        }
        if let Err(e) = state.poll() {
            state.view.status.set_text(&format!("{e:#}"));
        }
        state.sample();
        glib::ControlFlow::Continue
    });
}
pub fn launch(path: PathBuf) -> Result<()> {
    let app = gtk::Application::builder()
        .application_id("io.github.nglmercer.SubtitleOverlay")
        .flags(if path != crate::config::path() {
            gtk::gio::ApplicationFlags::NON_UNIQUE
        } else {
            gtk::gio::ApplicationFlags::empty()
        })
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
