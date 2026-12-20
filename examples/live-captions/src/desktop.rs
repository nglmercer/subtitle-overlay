mod art;
mod guide;
mod panel;
mod profile;
use crate::{
    config::Config,
    display::Display,
    engine::{self, Event, Session, SpeechStatus},
    i18n::{tr, Language},
    models,
    tray::Indicator,
};
use anyhow::{ensure, Result};
use gtk::{glib, prelude::*, Box as Panel, Orientation::*};
use ksni::blocking::TrayMethods;
use panel::{Dashboard, Page};
use profile::Profile;
use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    sync::mpsc::{self, Sender},
    thread,
    time::{Duration, Instant},
};

enum Background {
    Progress(bool, String, Option<f64>),
    Prepared(Result<()>),
    Enrolled(String, Result<tempfile::NamedTempFile>),
}

#[derive(Clone, Copy)]
pub enum Action {
    Open,
    Toggle,
    Preview,
    Save,
    Reload,
    RefreshAudio,
    Enroll,
    Install,
    Setup,
    Guide,
    Navigate(Page),
    Language(Language),
    Exit,
    Offline,
    Online,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Off,
    Starting,
    Live,
    Reconnecting,
}
impl Phase {
    fn title(self) -> &'static str {
        match self {
            Self::Off => tr("PREVIEW", "VISTA PREVIA"),
            Self::Starting => tr("STARTING", "INICIANDO"),
            Self::Live => tr("LIVE", "EN VIVO"),
            Self::Reconnecting => tr("RECONNECTING", "RECONECTANDO"),
        }
    }
    fn status(self) -> &'static str {
        match self {
            Self::Off => tr("Capture off", "Captura desactivada"),
            Self::Starting => tr("Starting local engines…", "Iniciando motores locales…"),
            Self::Live => tr("Listening · on this device", "Escuchando · en este equipo"),
            Self::Reconnecting => tr("Reconnecting audio…", "Reconectando audio…"),
        }
    }
}

struct Meter {
    panel: Panel,
    label: gtk::Label,
    bar: gtk::ProgressBar,
    busy: bool,
}
impl Meter {
    fn new(name: &str, tag: &str, icon: &str) -> Self {
        let panel = Panel::new(Vertical, 7);
        panel.add_css_class("meter");
        let row = Panel::new(Horizontal, 8);
        let image = gtk::Image::from_icon_name(icon);
        image.add_css_class("accent");
        row.append(&image);
        let title = panel::label(name, "heading");
        title.set_hexpand(true);
        row.append(&title);
        row.append(&panel::label(tag, "tag"));
        panel.append(&row);
        let label = panel::label(tr("Idle", "En espera"), "secondary");
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(35);
        panel.append(&label);
        let bar = gtk::ProgressBar::new();
        bar.set_pulse_step(0.06);
        panel.append(&bar);
        Self {
            panel,
            label,
            bar,
            busy: false,
        }
    }
    fn set(&mut self, msg: &str, progress: Option<f64>) {
        self.label.set_text(msg);
        self.label.set_tooltip_text(Some(msg));
        self.busy = progress.is_none();
        if let Some(f) = progress {
            self.bar.set_fraction(f)
        } else {
            self.bar.pulse()
        }
    }
}

struct State {
    window: gtk::ApplicationWindow,
    tx: Sender<Action>,
    profile: Profile,
    cfg: Config,
    audio: crate::audio::Sources,
    refresh_audio: mpsc::SyncSender<()>,
    monitors: Vec<String>,
    session: Option<Session>,
    cache: engine::Cache,
    retiring: Vec<Session>,
    exiting: Option<Instant>,
    screen: Display,
    view: Dashboard,
    setup: Option<Config>,
    onboarding: bool,
    redraw: bool,
    had_caption: bool,
    phase: Phase,
    speech_backend: Option<&'static str>,
    loaded: Option<(bool, usize)>,
    tray: Option<ksni::blocking::Handle<Indicator>>,
    available: Rc<Cell<bool>>,
    downloads: Option<mpsc::Receiver<Background>>,
}

impl State {
    fn retire(&mut self) {
        if let Some(session) = self.session.take() {
            session.cancel();
            self.retiring.push(session);
        }
    }
    fn phase(&mut self, phase: Phase) {
        self.redraw = true;
        self.phase = phase;
        self.view.phase(phase);
        self.view.status.set_text(phase.status());
    }
    fn speech_meter(&mut self) {
        let meter = &mut self.view.meters[0];
        match (self.phase, self.speech_backend) {
            (Phase::Live, Some(device)) => meter.set(
                &format!("{} · {}", device, tr("Listening", "Escuchando")),
                Some(1.),
            ),
            (Phase::Live, None) => meter.set(
                tr("Listening · loading Fluid", "Escuchando · cargando Fluid"),
                None,
            ),
            _ => meter.set(self.phase.status(), None),
        }
    }
    fn meters(&mut self) {
        if self.phase == Phase::Off {
            for meter in &mut self.view.meters {
                meter.set(tr("Idle", "En espera"), Some(0.));
            }
            return;
        }
        self.speech_meter();
        if let Some((enabled, count)) = self.loaded {
            self.view.meters[1].set(
                engine::model_status(enabled, count),
                Some(count as f64 / 2.),
            );
        } else {
            self.view.meters[1].set(tr("Loading models…", "Cargando modelos…"), None);
        }
    }
    fn stop(&mut self) {
        self.retire();
        self.screen = Display::default();
        self.phase(Phase::Off);
        if let Some(tray) = &self.tray {
            tray.update(|i| i.active = false);
        }
        self.meters();
    }
    fn start(&mut self, cfg: &Config) -> Result<()> {
        let next = Display::new(cfg)?;
        self.retire();
        self.screen = next;
        self.view.form.new_session();
        self.loaded = None;
        self.speech_backend = None;
        self.phase(Phase::Starting);
        self.meters();
        self.session = Some(Session::start_cached(
            cfg.clone(),
            None,
            Some(self.cache.clone()),
        ));
        if let Some(tray) = &self.tray {
            tray.update(|i| i.active = true);
        }
        Ok(())
    }
    fn load_form(&self) {
        self.view.form.audio_choices(&self.audio);
        self.view.form.choices("monitor", &self.monitors);
        self.view.form.load(&self.cfg);
    }
    fn apply(&mut self, cfg: Config) -> Result<()> {
        let language_changed = self.cfg.language != cfg.language;
        if self.cfg.needs_restart(&cfg) && self.session.is_some() {
            models::available(&cfg)?;
            self.start(&cfg)?;
        } else {
            let mut same_locale = self.cfg.clone();
            same_locale.language = cfg.language;
            if same_locale != cfg {
                if self.session.is_some() || self.screen.latest(&self.cfg).is_some() {
                    self.screen.apply(&cfg, cfg.backend != self.cfg.backend)?;
                }
                if let Some(session) = &self.session {
                    session.update(&cfg);
                }
            }
        }
        self.redraw = true;
        self.cfg = cfg;
        if language_changed {
            self.cfg.language.activate();
            let page = self.view.page;
            self.view = Dashboard::build(&self.window, &self.profile.path, &self.tx, &self.cfg);
            self.load_form();
            self.view.navigate(page, &self.cfg, self.phase);
            self.meters();
            if let Some(tray) = &self.tray {
                tray.update(|_| ());
            }
        } else {
            self.view.form.partial_controls(&self.cfg);
            if matches!(self.view.page, Page::Guide | Page::Models) {
                self.view.guide.refresh(&self.cfg);
            }
        }
        Ok(())
    }
    fn reload(&mut self, force: bool) -> Result<()> {
        if let Some((next, raw)) = self.profile.changed(force)? {
            if self.cfg != next {
                self.apply(next)?;
            }
            self.profile.accept(raw);
            self.view.form.load(&self.cfg);
            self.view
                .status
                .set_text(tr("Profile reloaded", "Perfil recargado"));
        }
        Ok(())
    }
    fn edit(&mut self, language: Option<Language>) -> Result<()> {
        self.redraw = true;
        let mut next = self.view.form.read(&self.cfg)?;
        if let Some(lang) = language {
            next.language = lang;
        }
        if next != self.cfg {
            self.apply(next)?;
            self.view.status.set_text(tr(
                "Applied · save to keep changes",
                "Aplicado · guarda para conservar los cambios",
            ));
        }
        Ok(())
    }
    fn preview_key(&self) -> String {
        if self.view.page == Page::Speakers {
            self.view.form.selected_profile()
        } else {
            String::new()
        }
    }
    fn action(&mut self, action: Action) -> Result<()> {
        self.redraw = true;
        if self.downloads.is_some()
            && !matches!(
                action,
                Action::Exit | Action::Open | Action::Online | Action::Offline
            )
        {
            return Ok(());
        }
        match action {
            Action::Guide => {
                let page = if self.view.page == Page::Guide {
                    Page::Voice
                } else {
                    Page::Guide
                };
                self.view.navigate(page, &self.cfg, self.phase);
            }
            Action::Enroll => {
                ensure!(
                    self.session.is_none(),
                    tr("Stop capture first", "Detén la captura primero")
                );
                self.edit(None)?;
                let name = self.view.form.enroll_name.text().trim().to_owned();
                ensure!(
                    !name.is_empty()
                        && !name.chars().any(char::is_control)
                        && !self.cfg.speakers.enrolled.contains_key(&name),
                    tr("Enter a new name", "Escribe un nombre nuevo")
                );
                let mut cfg = self.cfg.clone();
                cfg.input.source = self
                    .view
                    .form
                    .enroll_source
                    .active_id()
                    .unwrap()
                    .to_string();
                let (tx, rx) = mpsc::channel();
                self.downloads = Some(rx);
                self.view.downloading(true);
                self.view.status.set_text(tr(
                    "Recording one voice for 5 s…",
                    "Grabando una voz durante 5 s…",
                ));
                thread::spawn(move || {
                    let _ = tx.send(Background::Enrolled(
                        name,
                        crate::speaker::record(&cfg, None),
                    ));
                });
            }
            Action::RefreshAudio => {
                let _ = self.refresh_audio.try_send(());
            }
            Action::Navigate(page) => {
                if matches!(page, Page::Voice) {
                    let _ = self.refresh_audio.try_send(());
                }
                self.view.navigate(page, &self.cfg, self.phase)
            }
            Action::Language(language) => {
                if language != self.cfg.language {
                    if let Err(err) = self.edit(Some(language)) {
                        self.view.languages[self.cfg.language as usize].set_active(true);
                        return Err(err);
                    }
                }
            }
            Action::Online => self.available.set(true),
            Action::Offline => {
                self.available.set(false);
                self.window.present();
            }
            Action::Exit => {
                self.stop();
                self.exiting = Some(Instant::now());
                self.window.hide();
            }
            Action::Open => self.window.present(),
            Action::Save => {
                self.edit(None)?;
                self.profile.save(&self.cfg)?;
                self.view.form.finish_profile();
                self.view.form.reset();
                self.view
                    .status
                    .set_text(tr("Settings saved", "Ajustes guardados"));
            }
            Action::Reload => self.reload(true)?,
            Action::Toggle if self.session.is_some() => self.stop(),
            Action::Toggle => {
                let cfg = self.view.form.read(&self.cfg)?;
                self.start(&cfg)?;
                self.view.form.reset();
                self.view.form.partial_controls(&cfg);
                self.cfg = cfg;
                if self.view.page == Page::Guide {
                    self.view.navigate(Page::Voice, &self.cfg, self.phase);
                }
            }
            Action::Preview => {
                ensure!(
                    self.session.is_none(),
                    tr(
                        "Stop recording to test the overlay",
                        "Detén la captura para probar la vista previa"
                    )
                );
                self.screen
                    .preview_profile(&self.view.form.read(&self.cfg)?, &self.preview_key())?;
                self.view.status.set_text(tr(
                    "Preview · capture off",
                    "Vista previa · captura desactivada",
                ));
            }
            Action::Setup | Action::Install => self.prepare(matches!(action, Action::Setup))?,
        }
        Ok(())
    }
    fn prepare(&mut self, setup: bool) -> Result<()> {
        ensure!(
            self.session.is_none(),
            tr("Stop capture first", "Detén la captura primero")
        );
        self.edit(None)?;
        self.view.form.reset();
        let cfg = self.cfg.clone();
        let (tx, rx) = mpsc::channel();
        self.downloads = Some(rx);
        self.setup = setup.then(|| cfg.clone());
        self.view.downloading(true);
        self.meters();
        if cfg.mode == "original" {
            self.view.meters[1].set(tr("Original only", "Solo original"), Some(0.));
        }
        self.view.status.set_text(tr(
            "Checking files and downloading missing models…",
            "Verificando archivos y descargando modelos pendientes…",
        ));
        thread::spawn(move || {
            let mut last = None;
            let result = models::prepare(&cfg, true, |speech, fraction, name| {
                let percent = (fraction * 100.) as u32;
                if last == Some((speech, percent)) && fraction < 1. {
                    return;
                }
                last = Some((speech, percent));
                let _ = tx.send(Background::Progress(
                    speech,
                    format!("{percent}% · {name}"),
                    Some(fraction),
                ));
            })
            .and_then(|_| crate::translate::runtime().map(|_| ()));
            let _ = tx.send(Background::Prepared(result));
        });
        Ok(())
    }
    fn prepared(&mut self, result: Result<()>) -> Result<()> {
        self.view.downloading(false);
        self.onboarding = self.view.guide.refresh(&self.cfg);
        let setup = self.setup.take();
        for m in &mut self.view.meters {
            m.busy = false;
        }
        result?;
        if let Some(cfg) = setup {
            self.profile.save(&cfg)?;
            self.view.form.finish_profile();
            self.view.navigate(Page::Voice, &self.cfg, self.phase);
            self.view.status.set_text(tr(
                "Ready · start capture when you like",
                "Todo listo · inicia la captura cuando quieras",
            ));
        } else {
            self.view
                .status
                .set_text(tr("Models verified", "Modelos verificados"));
        }
        Ok(())
    }
    fn sample(&mut self) {
        let latest = self.screen.latest(&self.cfg);
        let has_caption = self.session.is_some() && latest.is_some();
        if !self.redraw && self.had_caption == has_caption {
            return;
        }
        self.redraw = false;
        self.had_caption = has_caption;
        self.view
            .wave
            .set_opacity(if has_caption { 0.2 } else { 1. });
        let key = if self.session.is_some() {
            latest.as_ref().map(|v| v.2.clone()).unwrap_or_default()
        } else {
            self.preview_key()
        };
        let style = self.cfg.voice_style(&key);
        let preview = (
            style.prefix(crate::display::SAMPLE.0),
            style.prefix(crate::display::SAMPLE.1),
        );
        let (original, translation) = if self.session.is_some() {
            latest
                .as_ref()
                .map(|(text, translation, _)| (text.as_str(), translation.as_deref()))
                .unwrap_or((self.phase.status(), None))
        } else {
            (preview.0.as_str(), Some(preview.1.as_str()))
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
            &style.translation_color
        } else {
            &style.foreground
        };
        let size = (style.font_size * 0.60).clamp(12., 28.);
        for (label, line, color, px) in [
            (&self.view.original, first, source_color, size),
            (
                &self.view.translated,
                text,
                &style.translation_color,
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
                match rx.try_recv() {
                    Ok(Background::Progress(voice, msg, p)) => Ok(Event::Progress(voice, msg, p)),
                    Ok(Background::Prepared(result)) => Ok(Event::End(result)),
                    Ok(Background::Enrolled(name, result)) => {
                        self.downloads = None;
                        self.view.downloading(false);
                        crate::speaker::store(&mut self.cfg, name, result?, |cfg| {
                            self.profile.save(cfg)
                        })?;
                        self.view.form.enroll_name.set_text("");
                        self.view.form.load(&self.cfg);
                        self.view.navigate(Page::Speakers, &self.cfg, self.phase);
                        self.view.status.set_text(tr(
                            "Voice registered · edit its profile",
                            "Voz registrada · edita su perfil",
                        ));
                        return Ok(());
                    }
                    Err(err) => Err(err),
                }
            } else if let Some(session) = &self.session {
                session.rx.try_recv()
            } else {
                break;
            };
            let event = match event {
                Ok(event) => event,
                Err(mpsc::TryRecvError::Empty) => break,
                Err(_) => Event::End(Err(anyhow::anyhow!(tr(
                    "Worker stopped unexpectedly",
                    "Proceso interrumpido"
                )))),
            };
            match event {
                Event::Speech(status) => {
                    match status {
                        SpeechStatus::Ready(backend) => {
                            self.speech_backend = Some(backend);
                            if self.phase == Phase::Live {
                                self.view.status.set_text(self.phase.status());
                            }
                        }
                        SpeechStatus::Listening => {
                            self.phase(Phase::Live);
                            self.speech_meter();
                            continue;
                        }
                        SpeechStatus::Reconnecting => self.phase(Phase::Reconnecting),
                        SpeechStatus::CpuFallback(_) => {
                            self.speech_backend = None;
                            self.view.status.set_text(tr(
                                "Vulkan unavailable · preparing CPU",
                                "Vulkan no disponible · preparando CPU",
                            ));
                        }
                    }
                    self.view.meters[0].set(&status.message(), status.fraction());
                }
                Event::Models { enabled, count } => {
                    self.loaded = Some((enabled, count));
                    self.view.meters[1].set(
                        engine::model_status(enabled, count),
                        Some(count as f64 / 2.),
                    );
                }
                Event::Progress(voice, s, p) => self.view.meters[usize::from(!voice)].set(&s, p),
                Event::End(result) => {
                    if self.downloads.take().is_some() {
                        return self.prepared(result);
                    }
                    self.stop();
                    return result;
                }
                _ => {
                    if let Event::Speaker(_, name) = &event {
                        self.view.form.include_speaker(name);
                    }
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
        .default_width(972)
        .default_height(760)
        .build();
    let style = gtk::CssProvider::new();
    style.load_from_data(concat!(
        include_str!("desktop.css"),
        "\n",
        include_str!("form.css")
    ));
    gtk::style_context_add_provider_for_display(
        &gtk::prelude::WidgetExt::display(&window),
        &style,
        gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
    );
    let mut profile = Profile::new(path);
    let mut cfg = Config::default();
    let mut error = None;
    match profile.changed(true) {
        Ok(Some((loaded, raw))) => {
            cfg = loaded;
            profile.accept(raw);
        }
        Err(e) => error = Some(e),
        Ok(None) => {}
    }
    cfg.language.activate();
    let view = Dashboard::build(&window, &profile.path, &tx, &cfg);
    let mut outputs = vec!["all".to_owned()];
    if let Ok(overlay) = Config::default().overlay() {
        outputs.extend(overlay.outputs().into_iter().map(|m| m.name));
    }
    let (sources_tx, sources) = mpsc::channel();
    let (refresh_audio, refresh) = mpsc::sync_channel(1);
    thread::spawn(move || {
        while sources_tx.send(crate::audio::sources()).is_ok() {
            if refresh.recv().is_err() {
                break;
            }
        }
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
        ("voice", "<Control>1", Action::Navigate(Page::Voice)),
        ("screen", "<Control>2", Action::Navigate(Page::Screen)),
        ("text", "<Control>3", Action::Navigate(Page::Text)),
        ("models", "<Control>4", Action::Navigate(Page::Models)),
        ("speakers", "<Control>5", Action::Navigate(Page::Speakers)),
        (
            "recognition",
            "<Control>6",
            Action::Navigate(Page::Recognition),
        ),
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
        onboarding: false,
        redraw: true,
        had_caption: false,
        speech_backend: None,
        window: window.clone(),
        tx,
        profile,
        cfg,
        monitors: outputs,
        audio: Default::default(),
        refresh_audio,
        phase: Phase::Off,
        loaded: None,
        session: None,
        cache: engine::Cache::default(),
        retiring: Vec::new(),
        exiting: None,
        screen: Display::default(),
        tray,
        available,
        downloads: None,
    };
    state.load_form();
    let setup = !state.profile.path.exists() || state.view.guide.refresh(&state.cfg);
    state.onboarding = setup;
    state.view.navigate(
        if setup { Page::Guide } else { Page::Voice },
        &state.cfg,
        state.phase,
    );
    if let Some(err) = error {
        state.view.status.set_text(&format!(
            "{} · {err}",
            tr("Invalid profile", "Perfil no válido")
        ));
    }
    state.sample();
    window.present();
    let mut tick = 0;
    glib::timeout_add_local(Duration::from_millis(40), move || {
        if window.application().is_none() {
            return glib::ControlFlow::Break;
        }
        if let Ok(list) = sources.try_recv() {
            state.view.form.audio_choices(&list);
            state.audio = list;
        }
        state.retiring.retain(|s| !s.finished());
        for action in rx.try_iter() {
            if state.exiting.is_some() {
                break;
            }
            if let Err(e) = state.action(action) {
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
            state.cache.expire();
            if state.downloads.is_none() {
                if let Err(e) = state.reload(false) {
                    state.view.status.set_text(&format!(
                        "{} · {e}",
                        tr(
                            "Keeping previous settings",
                            "Se mantienen los ajustes anteriores"
                        )
                    ));
                }
            }
            if state.tray.as_ref().is_some_and(|t| t.is_closed()) && state.available.replace(false)
            {
                window.present();
            }
        }
        if state.downloads.is_none() && state.view.form.pending() {
            if let Err(e) = state.edit(None) {
                state.view.status.set_text(&format!(
                    "{} · {e:#}",
                    tr("Check settings", "Revisa el ajuste")
                ));
            }
        }
        if let Err(e) = state.poll() {
            state.view.status.set_text(&format!("{e:#}"));
        }
        state
            .view
            .onboarding(state.onboarding && state.session.is_none());
        state.sample();
        glib::ControlFlow::Continue
    });
}
pub fn launch(path: PathBuf) -> Result<()> {
    // GTK 4.24.2 can report Wayland presentation feedback twice. Keep frame
    // callbacks and leave explicit protocol settings to the user.
    if (gtk::minor_version(), gtk::micro_version()) == (24, 2)
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var_os("GDK_WAYLAND_DISABLE").is_none()
    {
        std::env::set_var("GDK_WAYLAND_DISABLE", "wp_presentation");
    }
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
        tr("Could not start GTK", "No se pudo iniciar GTK")
    );
    Ok(())
}
