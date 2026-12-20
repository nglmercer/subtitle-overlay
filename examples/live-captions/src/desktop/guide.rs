use super::{
    button,
    panel::{label, Page},
    Action,
};
use crate::{config::Config, i18n::tr, models};
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::sync::mpsc::Sender;

pub struct Guide {
    pub page: Panel,
    details: [gtk::Label; 2],
    pub prepare: gtk::Button,
    pub test: gtk::Button,
    pub inventory: Panel,
    files: [gtk::Label; 2],
    pub install: gtk::Button,
}

fn step(num: &str, title: &str, action: &gtk::Button) -> (Panel, gtk::Label) {
    let row = Panel::new(Horizontal, 14);
    row.add_css_class("step");
    let badge = label(num, "step-number");
    badge.set_valign(gtk::Align::Center);
    row.append(&badge);
    let col = Panel::new(Vertical, 4);
    col.set_hexpand(true);
    col.append(&label(title, "heading"));
    let detail = label("", "secondary");
    detail.set_wrap(true);
    col.append(&detail);
    row.append(&col);
    action.set_valign(gtk::Align::Center);
    row.append(action);
    (row, detail)
}

impl Guide {
    pub fn new(tx: &Sender<Action>) -> Self {
        let page = Panel::new(Vertical, 0);
        page.add_css_class("guide");
        let voice = button(
            tr("Choose input", "Elegir entrada"),
            tx,
            Action::Navigate(Page::Voice),
        );
        let prepare = button(
            tr("Prepare & save", "Preparar y guardar"),
            tx,
            Action::Setup,
        );
        prepare.add_css_class("primary");
        let test = button(
            tr("Test overlay", "Probar en pantalla"),
            tx,
            Action::Preview,
        );
        let (first, input) = step("1", tr("Audio source", "Fuente de audio"), &voice);
        let identify = button(
            tr("Recognition", "Reconocimiento"),
            tx,
            Action::Navigate(Page::Recognition),
        );
        let (recognition, help) = step("2", tr("Identify voices", "Identificar voces"), &identify);
        help.set_text(tr(
            "Choose a single remote voice or automatic detection.",
            "Elige una sola voz remota o detección automática.",
        ));
        let edit = button(
            tr("Edit profiles", "Editar perfiles"),
            tx,
            Action::Navigate(Page::Speakers),
        );
        let (profiles, help) = step(
            "3",
            tr("Style each speaker", "Personalizar cada hablante"),
            &edit,
        );
        help.set_text(tr(
            "Set names, prefixes, colors and position.",
            "Configura nombres, prefijos, colores y posición.",
        ));
        let (second, size) = step(
            "4",
            tr("Set up local models", "Prepara los modelos locales"),
            &prepare,
        );
        let (third, hint) = step(
            "5",
            tr("Check the placement", "Comprueba la posición"),
            &test,
        );
        hint.set_text(tr(
            "Test without recording. Start capture when ready.",
            "Prueba sin grabar. Inicia la captura cuando quieras.",
        ));
        page.append(&first);
        page.append(&recognition);
        page.append(&profiles);
        page.append(&second);
        page.append(&third);
        let more = gtk::Expander::builder()
            .label(tr("How it works & shortcuts", "Cómo funciona y atajos"))
            .css_classes(["help"])
            .build();
        let tips = label(tr(
            "Pause briefly between phrases. Spanish and English translate both ways. Other languages and uncertain phrases stay in the original.\n\nSpeech uses Vulkan when available and falls back to CPU. ONNX Runtime is required. Model setup checks local files and downloads only what is missing or damaged. Audio stays on this computer.\n\nAlt+P   Test overlay      Ctrl+S   Save      F1   Guide      Ctrl+Q   Quit",
            "Haz una pausa entre frases. El español y el inglés se traducen en ambos sentidos. Los demás idiomas y las frases dudosas conservan el original.\n\nLa voz usa Vulkan si está disponible y CPU como respaldo. Se necesita ONNX Runtime. La preparación verifica los archivos y solo descarga los que falten o estén dañados. El audio se procesa en este equipo.\n\nAlt+P   Probar      Ctrl+S   Guardar      F1   Guía      Ctrl+Q   Salir"), "secondary");
        tips.set_wrap(true);
        tips.set_margin_top(10);
        more.set_child(Some(&tips));
        page.append(&more);

        let inventory = Panel::new(Vertical, 12);
        inventory.add_css_class("inventory");
        let files = [label("", "file-count"), label("", "file-count")];
        for (title, amount) in [
            tr("Speech · Fluid & Silero", "Voz · Fluid y Silero"),
            tr(
                "Translation & language detection",
                "Traducción y detección de idioma",
            ),
        ]
        .into_iter()
        .zip(&files)
        {
            let row = Panel::new(Horizontal, 10);
            let name = label(title, "heading");
            name.set_hexpand(true);
            name.set_wrap(true);
            row.append(&name);
            row.append(amount);
            inventory.append(&row);
        }
        let info = label(tr("Preparation checks file integrity and downloads missing models. Vulkan is selected automatically with CPU fallback.", "La preparación verifica los archivos y descarga los modelos que falten. Vulkan se selecciona automáticamente con respaldo en CPU."),"secondary");
        info.set_wrap(true);
        inventory.append(&info);
        let install = button(
            tr("Prepare models", "Preparar modelos"),
            tx,
            Action::Install,
        );
        install.add_css_class("primary");
        install.set_halign(gtk::Align::Start);
        inventory.append(&install);
        Self {
            page,
            prepare,
            test,
            details: [input, size],
            inventory,
            files,
            install,
        }
    }

    pub fn refresh(&self, cfg: &Config) -> bool {
        let mut pending = 0;
        for (label, (present, total, bytes)) in self.files.iter().zip(models::inventory(cfg)) {
            pending += bytes;
            let text = if total == 0 {
                tr("Off", "Desactivada").to_owned()
            } else if bytes == 0 {
                format!(
                    "{present}/{total}  {}",
                    tr("files found", "archivos presentes")
                )
            } else {
                format!(
                    "{present}/{total}  ·  {} MB {}",
                    bytes.div_ceil(1_000_000),
                    tr("missing", "pendientes")
                )
            };
            label.set_text(&text);
        }
        let app = cfg.input.system.starts_with("app:");
        let input = if app && cfg.input.source == "both" {
            tr("Microphone + application", "Micrófono + aplicación")
        } else if app && cfg.input.source == "system" {
            tr("Application audio", "Audio de aplicación")
        } else if cfg.input.source == "both" {
            tr("Microphone + System audio", "Micrófono + Audio del sistema")
        } else if cfg.input.source == "system" {
            tr("System audio", "Audio del sistema")
        } else if cfg.mic == "default" {
            tr("System microphone", "Micrófono del sistema")
        } else {
            &cfg.mic
        };
        self.details[0].set_ellipsize(gtk::pango::EllipsizeMode::Middle);
        self.details[0].set_text(input);
        self.details[0].set_tooltip_text(Some(input));
        let size = if pending > 0 {
            format!(
                "{} · {} MB",
                tr("Estimated download", "Descarga estimada"),
                pending.div_ceil(1_000_000)
            )
        } else {
            tr(
                "Local files found. Verify them before you start.",
                "Archivos locales detectados. Verifícalos antes de empezar.",
            )
            .into()
        };
        self.details[1].set_text(&size);
        pending > 0
    }
}
