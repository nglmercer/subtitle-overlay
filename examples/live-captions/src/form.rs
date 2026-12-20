use crate::{config::Config, i18n::tr};
use anyhow::{Context, Result};
use gtk::{prelude::*, Box as Panel, Orientation::*};
use std::{
    cell::Cell,
    path::PathBuf,
    rc::Rc,
    time::{Duration, Instant},
};
use subtitle_overlay::Placement;

mod fields;
use fields::*;

const MODES: [&str; 3] = ["bilingual", "original", "translation"];
const POSITIONS: [Placement; 3] = [
    Placement::TopCenter,
    Placement::Center,
    Placement::BottomCenter,
];

pub struct Form {
    pub widget: gtk::Stack,
    edited: Rc<Cell<Option<Instant>>>,
    mode: [gtk::ToggleButton; 3],
    source: gtk::ComboBoxText,
    system: gtk::ComboBoxText,
    diarize: gtk::CheckButton,
    mic: gtk::ComboBoxText,
    noise_reduction: gtk::ComboBoxText,
    model: gtk::ComboBoxText,
    partials: gtk::Switch,
    partial_ms: gtk::SpinButton,
    partial_hint: gtk::Label,
    partial_state: gtk::Label,
    backend: gtk::ComboBoxText,
    monitor: gtk::ComboBoxText,
    placement: [gtk::ToggleButton; 3],
    margin: gtk::SpinButton,
    max_width: gtk::SpinButton,
    ttl_ms: gtk::SpinButton,
    dynamic_duration: gtk::CheckButton,
    min_duration_ms: gtk::SpinButton,
    max_duration_ms: gtk::SpinButton,
    family: gtk::ComboBoxText,
    font_size: gtk::SpinButton,
    foreground: gtk::Entry,
    translation_color: gtk::Entry,
    outline_width: gtk::SpinButton,
    max_lines: gtk::SpinButton,
    models: gtk::Entry,
}

impl Form {
    pub fn build() -> Self {
        let widget = gtk::Stack::builder()
            .transition_type(gtk::StackTransitionType::Crossfade)
            .transition_duration(130)
            .vhomogeneous(false)
            .build();
        let voice = page(&widget, "voice");
        let mode = segments(
            &voice,
            tr("Show", "Mostrar"),
            [
                tr("Both languages", "Ambos idiomas"),
                tr("Original only", "Solo original"),
                tr("Translation only", "Solo traducción"),
            ],
            false,
        );
        let inputs = columns(&voice);
        let source = choice(
            &inputs,
            tr("Choose input", "Elegir entrada"),
            &[
                ("mic", tr("Microphone", "Micrófono")),
                ("system", tr("System audio", "Audio del sistema")),
                (
                    "both",
                    tr("Microphone + System audio", "Micrófono + Audio del sistema"),
                ),
            ],
        );
        let system = editable(&inputs, tr("System output", "Salida del sistema"));
        let diarize = gtk::CheckButton::with_label(tr(
            "Identify remote speakers",
            "Identificar hablantes remotos",
        ));
        voice.append(&diarize);
        let sources = columns(&voice);
        let mic = editable(&sources, tr("Microphone", "Micrófono"));
        let output = system.clone();
        let identify = diarize.clone();
        let microphone = mic.clone();
        source.connect_changed(move |source| {
            let id = value(source);
            microphone.set_sensitive(id != "system");
            output.set_sensitive(id != "mic");
            identify.set_sensitive(id != "mic");
        });
        let model = choice(
            &sources,
            tr("Translation model", "Modelo de traducción"),
            &[
                ("tiny", tr("Tiny · fastest", "Tiny · rápido")),
                ("small", tr("Small · balanced", "Small · equilibrado")),
                ("base", tr("Base · largest", "Base · mayor capacidad")),
            ],
        );
        let noise_reduction = choice(
            &voice,
            tr(
                "Noise reduction for speech detection",
                "Reducción de ruido para detectar voz",
            ),
            &[
                ("off", tr("Off", "Desactivada")),
                ("rnnoise", "RNNoise"),
                ("nano", "FastEnhancer Nano · ONNX"),
                ("large", "FastEnhancer Large · ONNX"),
            ],
        );
        let live = columns(&voice);
        let row = Panel::new(Horizontal, 10);
        let partials = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let title = tr("Show words as I speak", "Avances en vivo");
        let partial_state = gtk::Label::new(None);
        partials.update_property(&[gtk::accessible::Property::Label(title)]);
        row.append(&partials);
        row.append(&partial_state);
        row.set_height_request(36);
        field(&live, title, &row);
        let partial_ms = stepper(
            &live,
            tr("Update interval (ms)", "Intervalo (ms)"),
            200,
            5000,
            100,
        );
        let partial_hint = hint(&voice, "");

        let screen = page(&widget, "screen");
        let placement = segments(
            &screen,
            tr("Caption position", "Posición del texto"),
            [
                tr("Top", "Arriba"),
                tr("Center", "Centro"),
                tr("Bottom", "Abajo"),
            ],
            true,
        );
        let display = columns(&screen);
        let monitor = editable(&display, tr("Display", "Monitor"));
        let backend = choice(
            &display,
            tr("Window system", "Sistema gráfico"),
            &[
                ("auto", tr("Automatic", "Automático")),
                ("x11", "X11"),
                ("wayland", "Wayland"),
                ("gnome", "GNOME Shell"),
            ],
        );
        let layout = columns(&screen);
        let margin = stepper(&layout, tr("Margin (px)", "Margen (px)"), 0, 4096, 4);
        let max_width = stepper(
            &layout,
            tr("Max width (px)", "Ancho máximo (px)"),
            32,
            8192,
            32,
        );
        let dynamic_duration =
            gtk::CheckButton::with_label(tr("Automatic duration", "Duración automática"));
        screen.append(&dynamic_duration);
        let timing = columns(&screen);
        let ttl_ms = stepper(&timing, tr("Fixed (ms)", "Fija (ms)"), 300, 60000, 100);
        let min_duration_ms = stepper(&timing, tr("Minimum (ms)", "Mínima (ms)"), 300, 60000, 100);
        let max_duration_ms = stepper(&timing, tr("Maximum (ms)", "Máxima (ms)"), 300, 60000, 100);
        dynamic_duration
            .bind_property("active", &ttl_ms, "sensitive")
            .invert_boolean()
            .sync_create()
            .build();
        for spin in [&min_duration_ms, &max_duration_ms] {
            dynamic_duration
                .bind_property("active", spin, "sensitive")
                .sync_create()
                .build();
        }
        hint(&screen, tr(
            "Automatic timing uses 15 characters per second and the longer text in bilingual mode. Press Alt+P to preview.",
            "La duración automática usa 15 caracteres por segundo y el texto más largo en modo bilingüe. Prueba con Alt+P.",
        ));

        let text = page(&widget, "text");
        let typeface = columns(&text);
        let family = editable(&typeface, tr("Font", "Tipografía"));
        entry(&family).set_placeholder_text(Some(tr("System font", "Del sistema")));
        let mut fonts = widget.pango_context().list_families();
        fonts.sort_by_cached_key(|f| f.name().to_lowercase());
        for font in fonts {
            family.append_text(&font.name());
        }
        let font_size = stepper(&typeface, tr("Size (px)", "Tamaño (px)"), 6, 160, 1);
        font_size.set_digits(1);
        let colors = columns(&text);
        let foreground = color(&colors, tr("Original color", "Color original"));
        let translation_color = color(&colors, tr("Translation color", "Color de traducción"));
        let style = columns(&text);
        let outline_width = stepper(&style, tr("Outline (px)", "Contorno (px)"), 0, 8, 1);
        let max_lines = stepper(&style, tr("Max lines", "Máximo de líneas"), 1, 16, 1);
        hint(
            &text,
            tr(
                "Choose a swatch or enter a hex color such as #91E7FF.",
                "Pulsa una muestra o escribe un color hexadecimal como #91E7FF.",
            ),
        );

        let models = directory(&page(&widget, "models"));
        let form = Self {
            widget,
            edited: Rc::new(Cell::new(None)),
            mode,
            source,
            system,
            diarize,
            mic,
            noise_reduction,
            model,
            partials,
            partial_ms,
            partial_hint,
            partial_state,
            backend,
            monitor,
            placement,
            margin,
            max_width,
            ttl_ms,
            dynamic_duration,
            min_duration_ms,
            max_duration_ms,
            family,
            font_size,
            foreground,
            translation_color,
            outline_width,
            max_lines,
            models,
        };
        form.choices("mic", &[]);
        form.choices("monitor", &[]);
        form.watch();
        form
    }

    fn watch(&self) {
        for button in self.mode.iter().chain(&self.placement) {
            let edits = self.edited.clone();
            button.connect_toggled(move |_| edits.set(Some(Instant::now())));
        }
        for combo in [
            &self.source,
            &self.system,
            &self.mic,
            &self.noise_reduction,
            &self.model,
            &self.backend,
            &self.monitor,
            &self.family,
        ] {
            let edits = self.edited.clone();
            combo.connect_changed(move |_| edits.set(Some(Instant::now())));
        }
        for input in [&self.foreground, &self.translation_color, &self.models] {
            let edits = self.edited.clone();
            input.connect_changed(move |_| edits.set(Some(Instant::now())));
        }
        for spin in self.numbers() {
            let edits = self.edited.clone();
            spin.connect_changed(move |_| edits.set(Some(Instant::now())));
        }
        let edits = self.edited.clone();
        self.diarize
            .connect_toggled(move |_| edits.set(Some(Instant::now())));
        let edits = self.edited.clone();
        self.dynamic_duration
            .connect_toggled(move |_| edits.set(Some(Instant::now())));
        let edits = self.edited.clone();
        self.partials
            .connect_active_notify(move |_| edits.set(Some(Instant::now())));
    }

    fn numbers(&self) -> [&gtk::SpinButton; 9] {
        [
            &self.partial_ms,
            &self.margin,
            &self.max_width,
            &self.ttl_ms,
            &self.min_duration_ms,
            &self.max_duration_ms,
            &self.font_size,
            &self.outline_width,
            &self.max_lines,
        ]
    }

    pub fn pending(&self) -> bool {
        if self
            .edited
            .get()
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(240))
        {
            self.reset();
            true
        } else {
            false
        }
    }

    pub fn reset(&self) {
        self.edited.set(None);
    }

    pub fn partial_controls(&self, cfg: &Config) {
        self.model.set_sensitive(cfg.mode != "original");
        let show = cfg.mode != "translation";
        self.partials.set_sensitive(show);
        self.partial_ms.set_sensitive(show && cfg.partials);
        self.partial_state.set_text(if !show {
            tr("Unavailable", "No disponibles")
        } else if cfg.partials {
            tr("On", "Activados")
        } else {
            tr("Off", "Desactivados")
        });
        self.partial_hint.set_text(if !show {
            tr(
                "Translation only waits for the full sentence.",
                "«Solo traducción» espera a que termine la frase.",
            )
        } else if cfg.partials {
            tr(
                "Shorter intervals display captions sooner and use more processing power.",
                "Con intervalos cortos verás el texto antes y se usarán más recursos.",
            )
        } else {
            tr(
                "Captions appear when you finish speaking.",
                "Los subtítulos aparecen al terminar la frase.",
            )
        });
    }

    pub fn choices(&self, key: &str, list: &[String]) {
        if key == "mic" {
            self.choices("system", list);
        }
        let (combo, default, label) = match key {
            "system" => (&self.system, "default", tr("System default", "Del sistema")),
            "mic" => (&self.mic, "default", tr("System default", "Del sistema")),
            "monitor" => (
                &self.monitor,
                "all",
                tr("All displays", "Todos los monitores"),
            ),
            _ => return,
        };
        let pending = self.edited.get();
        let current = value(combo);
        combo.remove_all();
        combo.append(Some(default), label);
        for name in list.iter().filter(|name| {
            *name != default
                && match key {
                    "system" => name.ends_with(".monitor"),
                    "mic" => !name.ends_with(".monitor"),
                    _ => true,
                }
        }) {
            combo.append(Some(name), name);
        }
        set_editable(combo, &current);
        self.edited.set(pending);
    }

    pub fn load(&self, c: &Config) {
        for (button, mode) in self.mode.iter().zip(MODES) {
            button.set_active(c.mode == mode);
        }
        for (button, pos) in self.placement.iter().zip(POSITIONS) {
            button.set_active(c.placement == pos);
        }
        self.source.set_active_id(Some(&c.input.source));
        set_editable(&self.system, &c.input.system);
        self.diarize.set_active(c.diarization.enabled);
        set_editable(&self.mic, &c.mic);
        self.noise_reduction.set_active_id(Some(&c.noise_reduction));
        self.model.set_active_id(Some(&c.model));
        self.partials.set_active(c.partials);
        self.partial_ms.set_value(c.partial_ms as f64);
        self.backend.set_active_id(Some(&c.backend));
        set_editable(&self.monitor, &c.monitor);
        self.margin.set_value(c.margin.into());
        self.max_width.set_value(c.max_width.into());
        self.dynamic_duration.set_active(c.dynamic_duration);
        self.min_duration_ms.set_value(c.min_duration_ms as f64);
        self.max_duration_ms.set_value(c.max_duration_ms as f64);
        self.ttl_ms.set_value(c.ttl_ms as f64);
        entry(&self.family).set_text(&c.family);
        self.font_size.set_value(c.font_size.into());
        self.foreground.set_text(&c.foreground);
        self.translation_color.set_text(&c.translation_color);
        self.outline_width.set_value(c.outline_width.into());
        self.max_lines.set_value(c.max_lines.into());
        self.models.set_text(&c.models.to_string_lossy());
        self.partial_controls(c);
        self.reset();
    }

    pub fn read(&self, base: &Config) -> Result<Config> {
        let mut models = PathBuf::from(self.models.text().as_str());
        if let Ok(rest) = models.strip_prefix("~") {
            models = PathBuf::from(std::env::var_os("HOME").context("HOME")?).join(rest);
        }
        let cfg = Config {
            input: crate::config::Input {
                source: value(&self.source),
                system: value(&self.system),
                ..base.input.clone()
            },
            diarization: crate::config::Diarization {
                enabled: self.diarize.is_active(),
                ..base.diarization.clone()
            },
            mode: selected(&self.mode, MODES).to_owned(),
            mic: value(&self.mic),
            noise_reduction: value(&self.noise_reduction),
            model: value(&self.model),
            partials: self.partials.is_active(),
            partial_ms: number(&self.partial_ms)? as u64,
            backend: value(&self.backend),
            monitor: value(&self.monitor),
            placement: selected(&self.placement, POSITIONS),
            margin: number(&self.margin)? as u32,
            max_width: number(&self.max_width)? as u32,
            dynamic_duration: self.dynamic_duration.is_active(),
            min_duration_ms: number(&self.min_duration_ms)? as u64,
            max_duration_ms: number(&self.max_duration_ms)? as u64,
            ttl_ms: number(&self.ttl_ms)? as u64,
            family: value(&self.family),
            font_size: number(&self.font_size)? as f32,
            foreground: self.foreground.text().to_string(),
            translation_color: self.translation_color.text().to_string(),
            outline_width: number(&self.outline_width)? as u32,
            max_lines: number(&self.max_lines)? as u32,
            models,
            ..base.clone()
        };
        cfg.validate()?;
        Ok(cfg)
    }
}

fn selected<T: Copy>(buttons: &[gtk::ToggleButton; 3], options: [T; 3]) -> T {
    options[buttons
        .iter()
        .position(|button| button.is_active())
        .unwrap_or_default()]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Language;

    #[test]
    #[ignore = "requires a private GTK display"]
    fn localized_form_roundtrip() -> Result<()> {
        gtk::init()?;
        for language in [Language::English, Language::Spanish] {
            language.activate();
            let cfg = Config {
                language,
                font_size: 30.125,
                ..Config::default()
            };
            let form = Form::build();
            form.load(&cfg);
            for name in ["voice", "screen", "text", "models"] {
                assert!(form.widget.child_by_name(name).is_some());
            }
            assert_eq!(entry(&form.mic).text(), tr("System default", "Del sistema"));
            assert_eq!(
                entry(&form.monitor).text(),
                tr("All displays", "Todos los monitores")
            );
            assert_eq!(form.read(&cfg)?, cfg);
            form.source.set_active_id(Some("both"));
            form.diarize.set_active(true);
            entry(&form.system).set_text("speaker.monitor");
            entry(&form.mic).set_text("virtual.monitor");
            form.noise_reduction.set_active_id(Some("large"));
            assert!(form.ttl_ms.is_sensitive());
            assert!(!form.min_duration_ms.is_sensitive());
            form.dynamic_duration.set_active(true);
            assert!(!form.ttl_ms.is_sensitive());
            assert!(form.min_duration_ms.is_sensitive() && form.max_duration_ms.is_sensitive());
            form.min_duration_ms.set_text("1700");
            form.max_duration_ms.set_text("9100");
            form.choices("mic", &["default".into(), "other".into()]);
            form.placement[0].set_active(true);
            form.mode[2].set_active(true);
            form.partial_ms.set_text("2400");
            let changed = form.read(&cfg)?;
            assert_eq!(changed.language, language);
            assert!(changed.dynamic_duration);
            assert_eq!(
                (changed.min_duration_ms, changed.max_duration_ms),
                (1700, 9100)
            );
            assert_eq!(changed.input.source, "both");
            assert_eq!(changed.input.system, "speaker.monitor");
            assert!(changed.diarize());
            assert_eq!(changed.mic, "virtual.monitor");
            assert_eq!(changed.noise_reduction, "large");
            assert_eq!(changed.placement, Placement::TopCenter);
            assert_eq!(changed.mode, "translation");
            assert_eq!(changed.partial_ms, 2400);
            form.partial_controls(&changed);
            assert!(!form.partials.is_sensitive());
            assert!(!form.partial_ms.is_sensitive());
            assert!(changed.partials);
            form.load(&cfg);
            assert_eq!(form.read(&cfg)?, cfg);
        }
        Ok(())
    }
}
