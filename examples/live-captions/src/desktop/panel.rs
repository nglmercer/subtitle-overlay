use super::{art, button, guide::Guide, Action, Meter, Phase};
use crate::{
    config::Config,
    form::Form,
    i18n::{tr, Language},
};
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::{path::Path, sync::mpsc::Sender};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Voice,
    Screen,
    Text,
    Speakers,
    Recognition,
    Models,
    Guide,
}
impl Page {
    fn details(self) -> (&'static str, &'static str, &'static str) {
        match self {
            Self::Voice => (
                "voice",
                tr("Voice", "Voz"),
                tr("Voice & translation", "Voz y traducción"),
            ),
            Self::Screen => (
                "screen",
                tr("Display", "Pantalla"),
                tr("Display & position", "Pantalla y posición"),
            ),
            Self::Text => (
                "text",
                tr("Text style", "Estilo de texto"),
                tr("Text style", "Estilo de texto"),
            ),
            Self::Speakers => (
                "speakers",
                tr("Speakers", "Hablantes"),
                tr("Speaker profiles", "Perfiles de hablante"),
            ),
            Self::Recognition => (
                "recognition",
                tr("Recognition", "Reconocimiento"),
                tr("Voice recognition", "Reconocimiento de voz"),
            ),
            Self::Models => (
                "models",
                tr("Models", "Modelos"),
                tr("Local models", "Modelos locales"),
            ),
            Self::Guide => (
                "guide",
                tr("Guide", "Guía"),
                tr("Quick setup", "Configuración inicial"),
            ),
        }
    }
}

pub fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .css_classes([class])
        .build()
}

fn icon_button(icon: &str, text: &str, tx: &Sender<Action>, action: Action) -> gtk::Button {
    let button = button("", tx, action);
    let row = Panel::new(Horizontal, 9);
    row.set_halign(gtk::Align::Center);
    if let Action::Navigate(page) = action {
        row.append(&art::section_icon(page));
    } else {
        row.append(&gtk::Image::from_icon_name(icon));
    }
    row.append(&label(text, "action-text"));
    button.set_child(Some(&row));
    button.update_property(&[gtk::accessible::Property::Label(text)]);
    button
}

pub struct Dashboard {
    pub form: Form,
    pub page: Page,
    pub guide: Guide,
    pub meters: [Meter; 2],
    pub status: gtk::Label,
    pub original: gtk::Label,
    pub translated: gtk::Label,
    pub wave: gtk::DrawingArea,
    pub languages: [gtk::ToggleButton; 3],
    setup_link: gtk::Button,
    open_panel: gtk::Button,
    nav: Vec<(Page, gtk::Button)>,
    sidebar: Panel,
    title: gtk::Label,
    capture: gtk::Stack,
    preview: gtk::Button,
    caption_state: gtk::Label,
    engines: Panel,
    scroll: gtk::ScrolledWindow,
    save: gtk::Button,
    revert: gtk::Button,
}

impl Dashboard {
    pub fn build(
        window: &gtk::ApplicationWindow,
        path: &Path,
        tx: &Sender<Action>,
        cfg: &Config,
    ) -> Self {
        window.set_title(Some(tr("Live Captions", "Subtítulos en vivo")));
        let root = Panel::new(Horizontal, 0);
        root.add_css_class("captions");
        let sidebar = Panel::new(Vertical, 6);
        sidebar.add_css_class("sidebar");
        let brand = Panel::new(Horizontal, 10);
        brand.add_css_class("brand-row");
        brand.append(&art::logo());
        brand.append(&label(tr("Live Captions", "Subtítulos"), "brand-name"));
        sidebar.append(&brand);
        sidebar.append(&label(tr("SETTINGS", "AJUSTES"), "kicker"));
        let mut nav = Vec::new();
        for page in [
            Page::Voice,
            Page::Screen,
            Page::Text,
            Page::Speakers,
            Page::Recognition,
            Page::Models,
            Page::Guide,
        ] {
            let (_, name, _) = page.details();
            let b = icon_button("", name, tx, Action::Navigate(page));
            b.add_css_class("destination");
            b.child().unwrap().set_halign(gtk::Align::Start);
            if page == Page::Guide {
                let spacer = Panel::new(Vertical, 0);
                spacer.set_vexpand(true);
                sidebar.append(&spacer);
                b.set_tooltip_text(Some(tr("Toggle guide · F1", "Abrir o cerrar la guía · F1")));
            }
            sidebar.append(&b);
            nav.push((page, b));
        }
        let locale = Panel::new(Vertical, 8);
        locale.add_css_class("locale");
        locale.append(&label(
            tr("Interface language", "Idioma de la interfaz"),
            "secondary",
        ));
        let choices = Panel::new(Horizontal, 2);
        choices.set_homogeneous(true);
        choices.add_css_class("languages");
        let languages = [
            (
                Language::System,
                "Auto",
                tr("System default", "Del sistema"),
            ),
            (Language::English, "EN", "English"),
            (Language::Spanish, "ES", "Español"),
        ]
        .map(|(lang, name, description)| {
            let b = gtk::ToggleButton::with_label(name);
            b.set_tooltip_text(Some(description));
            b.update_property(&[gtk::accessible::Property::Label(description)]);
            let tx = tx.clone();
            b.connect_clicked(move |b| {
                if b.is_active() {
                    let _ = tx.send(Action::Language(lang));
                }
            });
            choices.append(&b);
            b
        });
        for b in &languages[1..] {
            b.set_group(Some(&languages[0]));
        }
        languages[cfg.language as usize].set_active(true);
        locale.append(&choices);
        sidebar.append(&locale);
        root.append(&sidebar);

        let main = Panel::new(Vertical, 0);
        main.set_hexpand(true);
        let header = Panel::new(Horizontal, 10);
        header.add_css_class("topbar");
        let title = label("", "headline");
        title.set_hexpand(true);
        title.set_ellipsize(gtk::pango::EllipsizeMode::End);
        header.append(&title);
        let capture = gtk::Stack::new();
        let start = icon_button(
            "audio-input-microphone-symbolic",
            tr("Start capture", "Iniciar captura"),
            tx,
            Action::Toggle,
        );
        start.add_css_class("primary");
        let stop = icon_button(
            "media-playback-stop-symbolic",
            tr("Stop capture", "Detener captura"),
            tx,
            Action::Toggle,
        );
        stop.add_css_class("stop");
        capture.add_named(&start, Some("start"));
        capture.add_named(&stop, Some("stop"));
        header.append(&capture);
        let open_panel = button(
            tr("Open panel", "Ir al panel"),
            tx,
            Action::Navigate(Page::Voice),
        );
        header.append(&open_panel);
        main.append(&header);
        let content = Panel::new(Vertical, 14);
        content.add_css_class("content");
        let stage = gtk::Overlay::builder()
            .css_classes(["stage"])
            .overflow(gtk::Overflow::Hidden)
            .build();
        let wave = art::waves();
        stage.set_child(Some(&wave));
        let canvas = Panel::new(Vertical, 6);
        canvas.add_css_class("canvas");
        let ribbon = Panel::new(Horizontal, 6);
        let caption_state = label("", "caption-state");
        caption_state.set_hexpand(true);
        ribbon.append(&caption_state);
        let preview = icon_button(
            "view-fullscreen-symbolic",
            tr("Test overlay", "Probar en pantalla"),
            tx,
            Action::Preview,
        );
        preview.add_css_class("test-overlay");
        preview.set_tooltip_text(Some(tr(
            "Show a sample on the desktop · Alt+P",
            "Muestra un ejemplo en el escritorio · Alt+P",
        )));
        ribbon.append(&preview);
        canvas.append(&ribbon);
        let lines = Panel::new(Vertical, 5);
        lines.set_vexpand(true);
        lines.set_valign(gtk::Align::Center);
        lines.add_css_class("lines");
        let line = || {
            gtk::Label::builder()
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(2)
                .justify(gtk::Justification::Center)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(60)
                .build()
        };
        let original = line();
        let translated = line();
        lines.append(&original);
        lines.append(&translated);
        canvas.append(&lines);
        stage.add_overlay(&canvas);
        stage.set_measure_overlay(&canvas, true);
        content.append(&stage);

        let engines = Panel::new(Horizontal, 12);
        engines.set_homogeneous(true);
        let meters = [
            Meter::new(
                tr("Speech", "Voz"),
                "Fluid Speech",
                "audio-input-microphone-symbolic",
            ),
            Meter::new(
                tr("Translation", "Traducción"),
                tr("Translation", "Traducción"),
                "preferences-desktop-locale-symbolic",
            ),
        ];
        meters[1].panel.add_css_class("translation");
        for meter in &meters {
            engines.append(&meter.panel);
        }
        content.append(&engines);

        let form = Form::build();
        let registration = tx.clone();
        form.enroll.connect_clicked(move |_| {
            let _ = registration.send(Action::Enroll);
        });
        let refresh = tx.clone();
        form.refresh_audio.connect_clicked(move |_| {
            let _ = refresh.send(Action::RefreshAudio);
        });
        let guide = Guide::new(tx);
        content.append(&form.widget);
        content.append(&guide.inventory);
        content.append(&guide.page);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&content)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        main.append(&scroll);
        let actions = Panel::new(Horizontal, 9);
        actions.add_css_class("footer");
        let status = label(tr("Capture off", "Captura desactivada"), "status");
        status.set_wrap(true);
        status.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        status.set_lines(3);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        status.set_hexpand(true);
        status.set_max_width_chars(55);
        status.set_tooltip_text(Some(&path.display().to_string()));
        actions.append(&status);
        let setup_link = button(
            tr("Back to setup", "Volver a la guía"),
            tx,
            Action::Navigate(Page::Guide),
        );
        setup_link.set_visible(false);
        actions.append(&setup_link);
        let revert = button(tr("Revert", "Revertir"), tx, Action::Reload);
        actions.append(&revert);
        let save = button(tr("Save changes", "Guardar cambios"), tx, Action::Save);
        save.set_tooltip_text(Some("Ctrl+S"));
        save.add_css_class("save");
        actions.append(&save);
        main.append(&actions);
        root.append(&main);
        window.set_child(Some(&root));
        Self {
            form,
            guide,
            meters,
            status,
            original,
            translated,
            wave,
            languages,
            setup_link,
            open_panel,
            nav,
            sidebar,
            title,
            capture,
            preview,
            caption_state,
            engines,
            scroll,
            save,
            revert,
            page: Page::Voice,
        }
    }

    pub fn navigate(&mut self, page: Page, cfg: &Config, phase: Phase) {
        self.page = page;
        let (name, _, title) = page.details();
        self.title.set_text(title);
        self.save.set_visible(page != Page::Guide);
        self.revert.set_visible(page != Page::Guide);
        for (item, b) in &self.nav {
            if *item == page {
                b.add_css_class("current")
            } else {
                b.remove_css_class("current")
            }
            b.update_state(&[gtk::accessible::State::Selected(Some(*item == page))]);
        }
        let setup = page == Page::Guide;
        self.guide.page.set_visible(setup);
        self.guide.inventory.set_visible(page == Page::Models);
        self.form.widget.set_visible(!setup);
        if !setup {
            self.form.widget.set_visible_child_name(name);
        }
        if setup || page == Page::Models {
            self.guide.refresh(cfg);
        }
        self.scroll.vadjustment().set_value(0.);
        self.phase(phase);
    }

    pub fn phase(&self, phase: Phase) {
        let active = phase != Phase::Off;
        self.capture
            .set_visible_child_name(if active { "stop" } else { "start" });
        self.capture.set_visible(active || self.page != Page::Guide);
        self.caption_state.set_text(phase.title());
        self.open_panel
            .set_visible(!active && self.page == Page::Guide);
        self.preview
            .set_visible(!active && self.page != Page::Guide);
        self.guide.test.set_sensitive(!active);
        self.guide.install.set_sensitive(!active);
        self.guide.prepare.set_sensitive(!active);
        self.engines.set_visible(
            active || !matches!(self.page, Page::Guide | Page::Speakers | Page::Recognition),
        );
    }

    pub fn onboarding(&self, needed: bool) {
        self.setup_link
            .set_visible(needed && self.page != Page::Guide);
    }

    pub fn downloading(&self, busy: bool) {
        for b in [
            &self.save,
            &self.revert,
            &self.guide.prepare,
            &self.guide.install,
        ] {
            b.set_sensitive(!busy);
        }
        self.open_panel.set_sensitive(!busy);
        self.setup_link.set_sensitive(!busy);
        self.guide.page.set_sensitive(!busy);
        self.preview.set_sensitive(!busy);
        self.sidebar.set_sensitive(!busy);
        self.capture.set_sensitive(!busy);
        self.form.widget.set_sensitive(!busy);
        self.engines.set_visible(
            busy || !matches!(self.page, Page::Guide | Page::Speakers | Page::Recognition),
        );
    }
}
