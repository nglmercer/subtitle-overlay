use super::{button, Action};
use crate::{config::Config, models};
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::sync::mpsc::Sender;

pub struct Guide {
    pub page: Panel,
    pub open: gtk::Button,
    pub prepare: gtk::Button,
    summary: gtk::Label,
}

impl Guide {
    pub fn new(tx: &Sender<Action>) -> Self {
        let page = Panel::new(Vertical, 9);
        page.add_css_class("guide");
        let heading = Panel::new(Horizontal, 8);
        let title = gtk::Label::builder()
            .label("Configura tus subtítulos")
            .xalign(0.)
            .hexpand(true)
            .css_classes(["guide-title"])
            .build();
        let summary = gtk::Label::builder().css_classes(["tag"]).build();
        heading.append(&title);
        heading.append(&summary);
        page.append(&heading);
        for (num, text) in [
            (
                "1",
                "Elige el micrófono y los subtítulos en Voz. Tiny es la opción más rápida.",
            ),
            (
                "2",
                "Prepara los modelos locales. Solo se descargan los archivos dañados o ausentes.",
            ),
            (
                "3",
                "Prueba la posición con Vista previa y luego pulsa Iniciar micrófono.",
            ),
        ] {
            let row = Panel::new(Horizontal, 10);
            let badge = gtk::Label::builder()
                .label(num)
                .css_classes(["number"])
                .build();
            let line = gtk::Label::builder()
                .label(text)
                .xalign(0.)
                .wrap(true)
                .hexpand(true)
                .build();
            row.append(&badge);
            row.append(&line);
            page.append(&row);
        }
        let more = gtk::Expander::builder()
            .label("Idiomas, aceleración y atajos")
            .build();
        let help = gtk::Label::builder().xalign(0.).wrap(true).margin_top(8)
            .label("Habla en español o inglés y haz una pausa al final de la frase. Los demás idiomas y las frases dudosas conservan el original.\n\nLa voz usa Vulkan si está disponible y cambia a CPU si falla. Se necesita ONNX Runtime. El audio se procesa en este equipo.\n\nAlt+P  Vista previa      Ctrl+S  Guardar      F1  Guía      Ctrl+Q  Salir")
            .build();
        more.set_child(Some(&help));
        page.append(&more);
        let prepare = button("Preparar y guardar", tx, Action::Setup);
        prepare.add_css_class("suggested-action");
        let open = button("Guía", tx, Action::Guide);
        open.set_tooltip_text(Some("Mostrar u ocultar la guía · F1"));
        Self {
            page,
            open,
            prepare,
            summary,
        }
    }
    pub fn refresh(&self, cfg: &Config) {
        let bytes = models::pending_bytes(cfg);
        let text = if bytes > 0 {
            format!("Descarga estimada · {} MB", bytes.div_ceil(1_000_000))
        } else {
            "Archivos locales detectados".to_owned()
        };
        self.summary.set_text(&text);
    }
}
