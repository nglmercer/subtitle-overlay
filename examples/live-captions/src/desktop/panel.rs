use super::{button, guide::Guide, Action, Meter};
use crate::{config::Config, form::Form};
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::{path::Path, sync::mpsc::Sender};

pub struct Dashboard {
    pub start: gtk::Button,
    pub preview: gtk::Button,
    pub install: gtk::Button,
    pub status: gtk::Label,
    pub original: gtk::Label,
    pub translated: gtk::Label,
    engines: Panel,
    pub meters: [Meter; 2],
    pub guide: Guide,
    pub stack: gtk::Stack,
    pub save: gtk::Button,
    pub revert: gtk::Button,
    pub wave: gtk::DrawingArea,
    pub caption_state: gtk::Label,
}

fn label(text: &str, class: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.)
        .css_classes([class])
        .build()
}

// Quiet static waveform keeps the sample readable without an animation timer.
fn waveform() -> gtk::DrawingArea {
    let area = gtk::DrawingArea::new();
    area.set_draw_func(|_, ctx, width, height| {
        let mid = height as f64 / 2.;
        ctx.set_line_cap(gtk::cairo::LineCap::Round);
        ctx.set_line_width(2.5);
        for i in 0..(width / 6) {
            let x = (i * 6 + 3) as f64;
            let distance = x.min(width as f64 - x);
            let fade = (1. - distance / (width as f64 * 0.28)).max(0.);
            let length = (0.18 + 0.82 * (x * 0.43).sin().abs())
                * (0.5 + 0.5 * (distance * 0.074).sin())
                * 32.
                * fade;
            ctx.set_source_rgba(0.27, 0.90, 0.80, 0.32 * fade);
            ctx.move_to(x, mid - length);
            ctx.line_to(x, mid + length);
            let _ = ctx.stroke();
        }
    });
    area
}

impl Dashboard {
    pub fn build(
        window: &gtk::ApplicationWindow,
        path: &Path,
        form: &Form,
        tx: &Sender<Action>,
    ) -> Self {
        let root = Panel::new(Vertical, 14);
        root.add_css_class("captions");
        let header = Panel::new(Horizontal, 10);
        let logo = gtk::DrawingArea::builder()
            .width_request(40)
            .height_request(40)
            .valign(gtk::Align::Center)
            .css_classes(["logo"])
            .build();
        logo.set_draw_func(|_, cr, _, _| {
            cr.set_line_cap(gtk::cairo::LineCap::Round);
            cr.set_line_width(3.2);
            cr.set_source_rgb(0.02, 0.14, 0.16);
            for (x, h) in [(10., 3.), (15., 7.), (20., 11.), (25., 5.), (30., 2.)] {
                cr.move_to(x, 20. - h);
                cr.line_to(x, 20. + h);
                let _ = cr.stroke();
            }
        });
        header.append(&logo);
        let title = label("Subtítulos en vivo", "headline");
        title.set_hexpand(true);
        header.append(&title);
        let guide = Guide::new(tx);
        header.append(&guide.open);
        let start = button("Iniciar micrófono", tx, Action::Toggle);
        start.add_css_class("suggested-action");
        header.append(&start);
        root.append(&header);

        let sample = gtk::Overlay::builder().css_classes(["sample"]).build();
        let lines = Panel::new(Vertical, 5);
        lines.set_valign(gtk::Align::Center);
        let caption_state = label("VISTA PREVIA", "eyebrow");
        caption_state.set_halign(gtk::Align::Center);
        lines.append(&caption_state);
        let line = || {
            gtk::Label::builder()
                .wrap(true)
                .wrap_mode(gtk::pango::WrapMode::WordChar)
                .lines(2)
                .justify(gtk::Justification::Center)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .max_width_chars(62)
                .build()
        };
        let original = line();
        let translated = line();
        lines.append(&original);
        lines.append(&translated);
        let wave = waveform();
        sample.set_child(Some(&wave));
        sample.add_overlay(&lines);
        sample.set_measure_overlay(&lines, true);
        let stack = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(150)
            .vhomogeneous(false)
            .build();
        stack.add_named(&sample, Some("preview"));
        stack.add_named(&guide.page, Some("guide"));
        let content = Panel::new(Vertical, 14);
        content.append(&stack);

        let engines = Panel::new(Horizontal, 12);
        engines.set_homogeneous(true);
        let meters = [
            Meter::new("Reconocimiento", "FLUID", "audio-input-microphone-symbolic"),
            Meter::new(
                "Traducción",
                "ES ↔ EN",
                "preferences-desktop-locale-symbolic",
            ),
        ];
        meters[1].panel.add_css_class("translation");
        for meter in &meters {
            engines.append(&meter.panel);
        }
        content.append(&engines);
        content.append(&form.widget);
        let scroll = gtk::ScrolledWindow::builder()
            .child(&content)
            .vexpand(true)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .build();
        root.append(&scroll);
        let status = label("Micrófono apagado", "status");
        status.set_wrap(true);
        status.set_hexpand(true);
        status.set_lines(3);
        status.set_ellipsize(gtk::pango::EllipsizeMode::End);
        status.set_valign(gtk::Align::End);
        status.set_max_width_chars(74);
        status.set_tooltip_text(Some(&path.display().to_string()));
        root.append(&status);

        let actions = Panel::new(Horizontal, 8);
        actions.add_css_class("footer");
        let install = button("Preparar modelos", tx, Action::Install);
        let preview = button("Vista previa", tx, Action::Preview);
        preview.set_tooltip_text(Some("Mostrar el texto en el escritorio · Alt+P"));
        let save = button("Guardar", tx, Action::Save);
        save.set_tooltip_text(Some("Guardar cambios · Ctrl+S"));
        save.add_css_class("suggested-action");
        let revert = button("Revertir", tx, Action::Reload);
        let space = Panel::new(Horizontal, 0);
        space.set_hexpand(true);
        actions.append(&install);
        actions.append(&preview);
        actions.append(&space);
        actions.append(&revert);
        actions.append(&save);
        actions.append(&guide.prepare);
        root.append(&actions);
        window.set_child(Some(&root));
        Self {
            start,
            preview,
            install,
            status,
            original,
            translated,
            engines,
            meters,
            guide,
            stack,
            save,
            revert,
            wave,
            caption_state,
        }
    }

    pub fn guiding(&self) -> bool {
        self.stack.visible_child_name().as_deref() == Some("guide")
    }

    pub fn show_guide(&self, cfg: &Config, show: bool) {
        if show {
            self.guide.refresh(cfg);
        }
        self.stack
            .set_visible_child_name(if show { "guide" } else { "preview" });
        self.guide
            .open
            .set_label(if show { "Ir al panel" } else { "Guía" });
        let active = self.start.has_css_class("destructive-action");
        self.start.set_visible(!show || active);
        self.engines.set_visible(!show || active);
        self.install.set_visible(!show);
        self.save.set_visible(!show);
        self.guide.prepare.set_visible(show && !active);
    }

    pub fn downloading(&self, busy: bool) {
        self.engines.set_visible(busy || !self.guiding());
        for b in [
            &self.install,
            &self.start,
            &self.save,
            &self.revert,
            &self.guide.prepare,
            &self.guide.open,
        ] {
            b.set_sensitive(!busy);
        }
    }
}
