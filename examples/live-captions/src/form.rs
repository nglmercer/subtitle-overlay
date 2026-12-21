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
mod profiles;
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
    profiles: Rc<profiles::Profiles>,
    mode: [gtk::ToggleButton; 3],
    source: gtk::ComboBoxText,
    system: gtk::ComboBoxText,
    pub refresh_audio: gtk::Button,
    diarize: gtk::CheckButton,
    pub enroll: gtk::Button,
    pub enroll_name: gtk::Entry,
    pub enroll_source: gtk::ComboBoxText,
    threshold: gtk::SpinButton,
    limit: gtk::SpinButton,
    mic: gtk::ComboBoxText,
    noise_reduction: gtk::ComboBoxText,
    engine: gtk::ComboBoxText,
    gpu: gtk::ComboBoxText,
    target_lang: gtk::ComboBoxText,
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
                (
                    "system",
                    tr("System or app audio", "Audio del sistema o app"),
                ),
                (
                    "both",
                    tr("Microphone + system or app", "Micrófono + sistema o app"),
                ),
            ],
        );
        let system = editable(&inputs, tr("Output or application", "Salida o aplicación"));
        let icon = gtk::CellRendererPixbuf::new();
        system.pack_start(&icon, false);
        system.reorder(&icon, 0);
        system.add_attribute(&icon, "gicon", 2);
        system.connect_changed(|combo| {
            let active = combo
                .active_iter()
                .and_then(|iter| combo.model()?.get::<Option<gtk::gio::Icon>>(&iter, 2));
            entry(combo).set_icon_from_gicon(gtk::EntryIconPosition::Primary, active.as_ref());
        });
        let diarize = gtk::CheckButton::with_label(tr(
            "Identify remote speakers",
            "Identificar hablantes remotos",
        ));
        let controls = Panel::new(Horizontal, 12);
        diarize.set_hexpand(true);
        controls.append(&diarize);
        let refresh_audio =
            gtk::Button::with_label(tr("Refresh applications", "Actualizar aplicaciones"));
        controls.append(&refresh_audio);
        voice.append(&controls);
        hint(
            &voice,
            tr(
                "Play audio in the app, refresh the list and choose its stream under Output or application.",
                "Reproduce audio en la app, actualiza la lista y elige su audio en Salida o aplicación."
            )
        );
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
        let engine = choice(
            &sources,
            tr("Translation engine", "Motor de traducción"),
            &[("marian", "Marian"), ("hymt", "HY-MT · experimental")],
        );
        let gpu = choice(
            &sources,
            "HY-MT · GPU",
            &[
                ("auto", tr("Automatic", "Automática")),
                ("true", "Vulkan"),
                ("false", "CPU"),
            ],
        );
        let target_lang = choice(
            &sources,
            tr("Target language", "Idioma de destino"),
            &[("auto", "ES ↔ EN")],
        );
        let targets = target_lang.clone();
        engine.connect_changed(move |engine| {
            let current = value(&targets);
            targets.remove_all();
            targets.append(Some("auto"), "ES ↔ EN");
            let hymt = value(engine) == "hymt";
            for (code, en, es) in crate::config::TARGETS {
                if hymt || matches!(code, "es" | "en") {
                    targets.append(Some(code), tr(en, es));
                }
            }
            if !targets.set_active_id(Some(&current)) {
                targets.set_active_id(Some("auto"));
            }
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

        let recognition = page(&widget, "recognition");
        let detect = gtk::CheckButton::with_label(tr(
            "Identify remote speakers",
            "Identificar hablantes remotos",
        ));
        diarize
            .bind_property("active", &detect, "active")
            .bidirectional()
            .sync_create()
            .build();
        diarize
            .bind_property("sensitive", &detect, "sensitive")
            .sync_create()
            .build();
        recognition.append(&detect);
        hint(&recognition,tr("Choose system or application audio in Voice first. Use a limit of 1 for one presenter.","Primero elige audio del sistema o de una app en Voz. Para un solo presentador, usa un límite de 1."));
        let tuning = columns(&recognition);
        let limit = stepper(
            &tuning,
            tr("Active speakers", "Hablantes activos"),
            1,
            10000,
            1,
        );
        let threshold = gtk::SpinButton::with_range(0., 1., 0.01);
        threshold.set_digits(3);
        threshold.set_numeric(true);
        field(
            &tuning,
            tr("Similarity threshold", "Umbral de similitud"),
            &threshold,
        );
        hint(&recognition,tr("Lower the threshold to group variations of one voice. Raise it if different voices share a label. Default: 0.60.","Baja el umbral si una voz aparece con varios nombres. Súbelo si se confunden dos voces. Valor inicial de 0,60."));
        let presets = Panel::new(Horizontal, 8);
        for (name, count, similarity) in [
            (tr("One voice", "Una voz"), 1, 0.6),
            (tr("Conversation", "Conversación"), 2, 0.55),
            (tr("Group", "Grupo"), 8, 0.6),
        ] {
            let preset = gtk::Button::with_label(name);
            let voices = limit.clone();
            let score = threshold.clone();
            let active = detect.clone();
            preset.connect_clicked(move |_| {
                if active.is_sensitive() {
                    active.set_active(true);
                }
                voices.set_value(count as f64);
                score.set_value(similarity);
            });
            presets.append(&preset);
        }
        recognition.append(&presets);
        recognition.append(&gtk::Separator::new(Horizontal));
        let registration = columns(&recognition);
        let enroll_name = gtk::Entry::new();
        enroll_name.set_placeholder_text(Some(tr("Person’s name", "Nombre de la persona")));
        field(
            &registration,
            tr("Register a voice", "Registrar una voz"),
            &enroll_name,
        );
        let enroll_source = choice(
            &registration,
            tr("Record from", "Grabar desde"),
            &[
                (
                    "system",
                    tr("Selected output or app", "Salida o app seleccionada"),
                ),
                ("mic", tr("Selected microphone", "Micrófono seleccionado")),
            ],
        );
        enroll_source.set_active(Some(0));
        let enroll = gtk::Button::with_label(tr(
            "Record 5 s and save settings",
            "Grabar 5 s y guardar ajustes",
        ));
        enroll.set_halign(gtk::Align::Start);
        recognition.append(&enroll);
        hint(&recognition,tr(
            "Prepare the speaker model first. Record one voice with consent. Only the voice vector is saved locally.",
            "Prepara primero el modelo de hablantes. Graba una sola voz con permiso. Solo se guarda el vector de voz localmente.",
        ));
        let edited = Rc::new(Cell::new(None));
        let profiles = profiles::Profiles::new(&page(&widget, "speakers"), edited.clone());
        let text = &page(&widget, "text");
        let typeface = columns(text);
        let family = editable(&typeface, tr("Font", "Tipografía"));
        entry(&family).set_placeholder_text(Some(tr("System font", "Del sistema")));
        let mut fonts = widget.pango_context().list_families();
        fonts.sort_by_cached_key(|f| f.name().to_lowercase());
        for font in fonts {
            family.append_text(&font.name());
        }
        let font_size = stepper(&typeface, tr("Size (px)", "Tamaño (px)"), 6, 160, 1);
        font_size.set_digits(1);
        let colors = columns(text);
        let foreground = color(&colors, tr("Original color", "Color original"));
        let translation_color = color(&colors, tr("Translation color", "Color de traducción"));
        let style = columns(text);
        let outline_width = stepper(&style, tr("Outline (px)", "Contorno (px)"), 0, 8, 1);
        let max_lines = stepper(&style, tr("Max lines", "Máximo de líneas"), 1, 16, 1);
        hint(
            text,
            tr(
                "Choose a swatch or enter a hex color such as #91E7FF.",
                "Pulsa una muestra o escribe un color hexadecimal como #91E7FF.",
            ),
        );

        let models = directory(&page(&widget, "models"));
        let form = Self {
            widget,
            edited,
            profiles,
            mode,
            source,
            system,
            refresh_audio,
            diarize,
            enroll,
            enroll_name,
            enroll_source,
            threshold,
            limit,
            mic,
            noise_reduction,
            engine,
            gpu,
            target_lang,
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
        form.audio_choices(&Default::default());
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
            &self.profiles.target,
            &self.profiles.position,
            &self.source,
            &self.system,
            &self.mic,
            &self.noise_reduction,
            &self.engine,
            &self.gpu,
            &self.target_lang,
            &self.model,
            &self.backend,
            &self.monitor,
            &self.family,
        ] {
            let edits = self.edited.clone();
            combo.connect_changed(move |_| edits.set(Some(Instant::now())));
        }
        for input in [
            &self.profiles.name,
            &self.profiles.original,
            &self.profiles.translated,
            &self.foreground,
            &self.translation_color,
            &self.models,
        ] {
            let edits = self.edited.clone();
            input.connect_changed(move |_| edits.set(Some(Instant::now())));
        }
        for spin in self.numbers() {
            let edits = self.edited.clone();
            spin.connect_changed(move |_| edits.set(Some(Instant::now())));
        }
        for toggle in [&self.profiles.master, &self.profiles.prefix] {
            let edits = self.edited.clone();
            toggle.connect_toggled(move |_| edits.set(Some(Instant::now())));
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

    fn numbers(&self) -> [&gtk::SpinButton; 12] {
        [
            &self.partial_ms,
            &self.margin,
            &self.max_width,
            &self.ttl_ms,
            &self.min_duration_ms,
            &self.max_duration_ms,
            &self.limit,
            &self.threshold,
            &self.profiles.size,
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
        self.model
            .set_sensitive(cfg.mode != "original" && !cfg.translation.hymt());
        self.gpu.set_sensitive(cfg.translation.hymt());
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

    pub fn audio_choices(&self, sources: &crate::audio::Sources) {
        self.choices("mic", &sources.devices);
        let pending = self.edited.get();
        let current = value(&self.system);
        let model = gtk::ListStore::new(&[
            String::static_type(),
            String::static_type(),
            gtk::gio::Icon::static_type(),
        ]);
        let add = |id: &str, name: &str, icon: &str| {
            let icon = gtk::gio::Icon::for_string(icon).ok();
            model.insert_with_values(None, &[(0, &name), (1, &id), (2, &icon)]);
        };
        add(
            "default",
            tr("Default system audio", "Audio del sistema predeterminado"),
            "audio-speakers-symbolic",
        );
        for app in &sources.applications {
            add(&app.id, &app.name, &app.icon);
        }
        for device in sources
            .devices
            .iter()
            .filter(|name| name.ends_with(".monitor"))
        {
            add(
                device,
                device.trim_end_matches(".monitor"),
                "audio-card-symbolic",
            );
        }
        self.system.set_model(Some(&model));
        set_editable(&self.system, &current);
        self.edited.set(pending);
    }
    pub fn choices(&self, key: &str, list: &[String]) {
        let (combo, default, label) = match key {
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
        for name in list
            .iter()
            .filter(|name| *name != default && (key != "mic" || !name.ends_with(".monitor")))
        {
            combo.append(Some(name), name);
        }
        set_editable(combo, &current);
        self.edited.set(pending);
    }

    pub fn include_speaker(&self, name: &str) {
        self.profiles.include_speaker(name);
    }
    pub fn selected_profile(&self) -> String {
        self.profiles.selected()
    }
    pub fn new_session(&self) {
        self.profiles.new_session();
    }
    pub fn finish_profile(&self) {
        if !self.profiles.selected().is_empty() {
            self.profiles.finish();
        }
    }
    pub fn load(&self, c: &Config) {
        self.profiles.load(c);
        for (button, mode) in self.mode.iter().zip(MODES) {
            button.set_active(c.mode == mode);
        }
        for (button, pos) in self.placement.iter().zip(POSITIONS) {
            button.set_active(c.placement == pos);
        }
        self.source.set_active_id(Some(&c.input.source));
        set_editable(&self.system, &c.input.system);
        self.diarize.set_active(c.diarization.enabled);
        self.limit.set_value(c.diarization.max_speakers as f64);
        self.threshold
            .set_value(c.diarization.similarity_threshold.into());
        set_editable(&self.mic, &c.mic);
        self.noise_reduction.set_active_id(Some(&c.noise_reduction));
        self.engine.set_active_id(Some(&c.translation.engine));
        self.target_lang
            .set_active_id(Some(&c.translation.target_lang));
        self.gpu.set_active_id(Some(match c.translation.gpu {
            crate::config::Gpu::Auto => "auto",
            crate::config::Gpu::Enabled(true) => "true",
            crate::config::Gpu::Enabled(false) => "false",
        }));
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
        let mut cfg = Config {
            input: crate::config::Input {
                source: value(&self.source),
                system: value(&self.system),
                ..base.input.clone()
            },
            diarization: crate::config::Diarization {
                enabled: self.diarize.is_active(),
                similarity_threshold: number(&self.threshold)? as f32,
                max_speakers: number(&self.limit)? as usize,
            },
            mode: selected(&self.mode, MODES).to_owned(),
            mic: value(&self.mic),
            noise_reduction: value(&self.noise_reduction),
            translation: crate::config::Translation {
                engine: value(&self.engine),
                target_lang: value(&self.target_lang),
                gpu: match value(&self.gpu).as_str() {
                    "auto" => crate::config::Gpu::Auto,
                    id => crate::config::Gpu::Enabled(id == "true"),
                },
            },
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
        self.profiles.read(&mut cfg)?;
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
            for name in [
                "voice",
                "screen",
                "text",
                "models",
                "speakers",
                "recognition",
            ] {
                assert!(form.widget.child_by_name(name).is_some());
            }
            assert_eq!(entry(&form.mic).text(), tr("System default", "Del sistema"));
            assert_eq!(
                entry(&form.monitor).text(),
                tr("All displays", "Todos los monitores")
            );
            assert_eq!(form.read(&cfg)?, cfg);
            assert!(!form.target_lang.set_active_id(Some("fr")));
            assert!(form.engine.set_active_id(Some("hymt")));
            assert!(form.target_lang.set_active_id(Some("fr")));
            assert!(form.gpu.set_active_id(Some("false")));
            let hy = form.read(&cfg)?;
            assert!(hy.translation.hymt());
            assert_eq!(hy.translation.target_lang, "fr");
            assert_eq!(hy.translation.gpu, crate::config::Gpu::Enabled(false));
            form.load(&cfg);
            assert_eq!(form.read(&cfg)?, cfg);
            form.profiles.open(None, None);
            assert_eq!(form.selected_profile(), "speaker:Speaker 1");
            form.profiles.prefix.set_active(false);
            form.profiles.name.set_text("Ana");
            form.profiles.translated.set_text("#123456");
            form.profiles.size.set_value(38.);
            form.profiles.position.set_active_id(Some("top"));
            form.profiles.finish();
            let styled = form.read(&cfg)?;
            let saved = Config::parse(&toml::to_string(&styled)?)?;
            assert_eq!(saved.voice_style("speaker:Speaker 1").label, "Ana");
            assert_eq!(saved.voice_style("speaker:Speaker 1").font_size, 38.);
            assert_eq!(
                saved.voice_style("speaker:Speaker 1").translation_color,
                "#123456"
            );
            assert!(!saved.profiles.contains_key("mic"));
            assert!(!cfg.needs_restart(&saved));
            let style = saved.voice_style("speaker:Speaker 1");
            assert_eq!(style.prefix("hola"), "hola");
            assert_eq!(style.placement, Some(Placement::TopCenter));
            form.profiles.master.set_active(false);
            assert_eq!(
                form.read(&cfg)?.voice_style("system").prefix("hola"),
                "hola"
            );
            form.profiles.master.set_active(true);
            form.profiles.open(None, Some(&style));
            assert!(form.profiles.target.set_active_id(Some("system")));
            form.profiles.finish();
            assert_eq!(form.read(&cfg)?.voice_style("system").font_size, 38.);
            form.profiles.remove("system");
            form.profiles.remove("speaker:Speaker 1");
            assert_eq!(form.read(&cfg)?, cfg);
            form.source.set_active_id(Some("both"));
            let sources = crate::audio::Sources {
                devices: vec!["speaker.monitor".into()],
                applications: vec![crate::audio::apps::Application {
                    id: "app:42".into(),
                    name: "Player".into(),
                    icon: "audio-x-generic-symbolic".into(),
                }],
            };
            form.audio_choices(&sources);
            assert!(form.system.set_active_id(Some("app:42")));
            assert!(entry(&form.system).text().contains("Player"));
            form.audio_choices(&sources);
            let selected = form.read(&cfg)?;
            assert_eq!(selected.input.system, "app:42");
            assert_eq!(selected.input.source, "both");
            form.audio_choices(&Default::default());
            assert_eq!(form.read(&cfg)?.input.system, "app:42");
            form.audio_choices(&sources);
            assert_eq!(form.system.active_id().as_deref(), Some("app:42"));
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
