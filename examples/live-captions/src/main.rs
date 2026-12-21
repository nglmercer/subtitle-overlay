mod audio;
#[cfg(test)]
mod bench;
mod config;
#[cfg(feature = "desktop")]
mod desktop;
mod display;
mod engine;
#[cfg(feature = "desktop")]
mod form;
mod graph;
mod hymt;
mod i18n;
mod language;
mod models;
mod phrases;
mod speaker;
mod speech;
mod translate;
#[cfg(feature = "desktop")]
mod tray;
mod vulkan;
use anyhow::{bail, Context, Result};
use config::Config;
use engine::{Event, Session};
use i18n::{tr, Language};
use std::path::PathBuf;

fn engine_name(speech: bool) -> &'static str {
    if speech {
        tr("Speech", "Voz")
    } else {
        tr("Translation", "Traducción")
    }
}

fn report_progress(metrics: bool, speech: bool, text: &str, fraction: Option<f64>) {
    if metrics {
        println!(
            "{}",
            serde_json::json!({"engine":if speech{"speech"}else{"translation"},"progress":fraction})
        );
    }
    eprintln!("{} · {text}", engine_name(speech));
}

fn show_help() {
    let title = tr("Live Captions for Linux", "Subtítulos en vivo para Linux");
    let usage = tr("Usage", "Uso");
    let text = tr("TEXT", "TEXTO");
    let device = tr("DEVICE", "DISPOSITIVO");
    let options = tr("Options", "Opciones");
    let path = tr("PATH", "RUTA");
    let preference = tr(
        "Set language = \"en\", \"es\" or \"system\" in the TOML profile.",
        "Configura language = \"en\", \"es\" o \"system\" en el perfil TOML.",
    );
    println!(
        "{title}

{usage}
  live-captions [gui|prepare|verify|preview|install]
  live-captions translate es-en|en-es|SOURCE-TARGET {text}
  live-captions --file WAV | --mic {device}
  live-captions --source mic|system|both [--system MONITOR|app:SERIAL] [--diarize]
  live-captions enroll --name NAME [--file WAV | --source mic|system]

{options}
  --config {path}  --models {path}
  --model tiny|small|base  --speech-device cpu|vulkan
  --noise-reduction off|rnnoise|nano|large
  --mode bilingual|original|translation
  --no-partials  --no-overlay  --metrics  --print-text

{preference}"
    );
}

fn main() -> Result<()> {
    Language::System.activate();
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--fluid-vulkan-worker"] {
        return vulkan::serve();
    }
    let mut take = |arg: &str| -> Result<Option<String>> {
        if let Some(i) = args.iter().position(|s| s == arg) {
            args.remove(i);
            anyhow::ensure!(
                i < args.len(),
                "{} {arg}",
                tr("Missing value for", "Falta el valor de")
            );
            return Ok(Some(args.remove(i)));
        }
        Ok(None)
    };
    let path = take("--config")?
        .map(PathBuf::from)
        .unwrap_or_else(config::path);
    // Even help and usage errors honor an explicit language preference.
    // Keep the GUI and --help accessible when the profile needs repair.
    let profile = Config::load(&path);
    if let Ok(cfg) = &profile {
        cfg.language.activate();
    }
    let model = take("--model")?;
    let speech_device = take("--speech-device")?;
    let root = take("--models")?;
    let mode = take("--mode")?;
    let file = take("--file")?.map(PathBuf::from);
    let noise_reduction = take("--noise-reduction")?;
    let source = take("--source")?;
    let system = take("--system")?;
    let name = take("--name")?;
    let mic = take("--mic")?;
    let mut flag = |arg: &str| {
        if let Some(i) = args.iter().position(|s| s == arg) {
            args.remove(i);
            true
        } else {
            false
        }
    };
    let diarize = flag("--diarize");
    let headless = flag("--no-overlay");
    let metrics = flag("--metrics");
    let dump = flag("--print-text");
    let no_partials = flag("--no-partials");
    let command = args.first().map(String::as_str).unwrap_or(
        if source.is_some() || mic.is_some() || file.is_some() {
            "run"
        } else {
            "gui"
        },
    );
    if command == "--help" || command == "-h" {
        show_help();
        return Ok(());
    }
    anyhow::ensure!(
        file.is_none() || mic.is_none(),
        tr(
            "Choose a single audio source",
            "Elige una sola fuente de audio"
        )
    );
    anyhow::ensure!(
        args.len() <= 1 || (command == "translate" && args.len() == 3),
        tr("Invalid arguments", "Argumentos no válidos")
    );
    if command == "gui" {
        #[cfg(feature = "desktop")]
        return desktop::launch(path);
        #[cfg(not(feature = "desktop"))]
        bail!(tr(
            "Build with the desktop feature",
            "Compila con la función desktop"
        ))
    }
    let mut cfg = profile?;
    if let Some(mode) = noise_reduction {
        cfg.noise_reduction = mode;
    }
    if let Some(device) = speech_device {
        cfg.speech_device = device;
    }
    if let Some(m) = model {
        cfg.model = m;
    }
    if let Some(root) = root {
        cfg.models = std::path::absolute(root)?;
    }
    if let Some(mode) = mode {
        cfg.mode = mode
    }
    let capture = source.is_some() || mic.is_some();
    if let Some(source) = source {
        cfg.input.source = source;
    } else if file.is_some() && cfg.input.source == "both" {
        cfg.input.source = "system".into();
    } else if mic.is_some() {
        cfg.input.source = "mic".into();
    }
    if let Some(system) = system {
        cfg.input.system = system;
    }
    cfg.diarization.enabled |= diarize;
    anyhow::ensure!(
        cfg.input.source != "both" || (file.is_none() && command != "enroll"),
        "Choose a single source for replay or enrollment"
    );
    if let Some(mic) = mic {
        cfg.mic = mic
    }
    if no_partials {
        cfg.partials = false
    }
    cfg.validate()?;
    match command {
        "enroll" => {
            let mut saved = Config::load(&path)?;
            speaker::enroll(
                &cfg,
                &mut saved,
                &path,
                name.context("Use --name NAME")?,
                file.as_deref(),
            )
        }
        "install" => install(),
        "prepare" | "verify" => {
            let mut last = usize::MAX;
            models::prepare(&cfg, command == "prepare", |speech, p, label| {
                let pc = (p * 100.) as usize;
                if pc != last {
                    eprintln!("{} {pc}% · {label}", engine_name(speech));
                    last = pc;
                }
            })
        }
        "translate" => {
            let route = args.get(1).context(tr(
                "Choose a translation direction",
                "Elige una dirección de traducción",
            ))?;
            let text = args.get(2).context(tr(
                "Enter text to translate",
                "Escribe el texto que quieres traducir",
            ))?;
            if cfg.translation.hymt() {
                let target = cfg.translation.route_target(route).context(tr(
                    "Invalid direction for this profile",
                    "Dirección no válida para este perfil",
                ))?;
                let mut mt = hymt::Translator::open(&cfg, &|| true)?;
                mt.set_direction(target);
                println!("{}", mt.translate(text)?);
                return Ok(());
            }
            anyhow::ensure!(
                matches!(route.as_str(), "es-en" | "en-es")
                    && cfg.translation.route_target(route).is_some(),
                tr(
                    "Invalid translation direction",
                    "Dirección de traducción no válida"
                )
            );
            let mut mt = translate::Translator::open(
                &translate::runtime()?,
                &cfg.models,
                &cfg.model,
                route,
            )?;
            println!("{}", mt.translate(text)?);
            Ok(())
        }
        "preview" => {
            let mut display = display::Display::default();
            display.preview(&cfg)?;
            std::thread::sleep(display.remaining(&cfg));
            Ok(())
        }
        "run" if file.is_some() || capture => {
            let mut screen = if headless {
                display::Display::default()
            } else {
                display::Display::new(&cfg)?
            };
            let session = Session::start(cfg.clone(), file);
            // A queued translation can outlive its two-row overlay entry.
            let mut pending_profiles = std::collections::HashMap::new();
            for event in &session.rx {
                screen.update(&cfg, &event)?;
                match event {
                    Event::Models { enabled, count } => report_progress(
                        metrics,
                        false,
                        engine::model_status(enabled, count),
                        Some(count as f64 / 2.),
                    ),
                    Event::Speech(state) => {
                        report_progress(metrics, true, &state.message(), state.fraction())
                    }
                    Event::Progress(speech, text, fraction) => {
                        report_progress(metrics, speech, &text, fraction)
                    }
                    Event::Original(id, text, done, route) => {
                        if metrics {
                            println!(
                                "{}",
                                serde_json::json!({"id":id,"final":done,"route":route,"source":cfg.origin(id)})
                            );
                        }
                        if dump {
                            println!("{}", screen.labeled(&cfg, id, &text));
                            if done && route.is_some() {
                                pending_profiles.insert(
                                    id,
                                    screen
                                        .profile(id)
                                        .unwrap_or_else(|| cfg.origin(id))
                                        .to_owned(),
                                );
                            }
                        }
                    }
                    Event::Translated(id, text) => {
                        if metrics {
                            println!("{}", serde_json::json!({"id":id,"translated":true}));
                        }
                        if dump {
                            let profile = pending_profiles
                                .remove(&id)
                                .unwrap_or_else(|| cfg.origin(id).to_owned());
                            println!("{}", cfg.voice_style(&profile).prefix(&text));
                        }
                    }
                    Event::Speaker(id, label) => {
                        if let Some(profile) = pending_profiles.get_mut(&id) {
                            *profile = format!("speaker:{label}");
                        }
                        if metrics && !dump {
                            println!("{}", serde_json::json!({"id":id,"speaker_resolved":true}));
                        } else if dump && metrics {
                            println!("{}", serde_json::json!({"id":id,"speaker":label}));
                        }
                    }
                    Event::Fallback(id) => {
                        pending_profiles.remove(&id);
                    }
                    Event::End(r) => {
                        r?;
                        if !headless {
                            std::thread::sleep(screen.remaining(&cfg));
                        }
                        return Ok(());
                    }
                }
            }
            bail!(tr(
                "The engine stopped unexpectedly",
                "El motor se cerró de forma inesperada"
            ))
        }
        _ => bail!(tr(
            "Invalid arguments. See --help",
            "Argumentos no válidos. Consulta --help"
        )),
    }
}
fn install() -> Result<()> {
    let data = config::data();
    let apps = data.parent().context("XDG_DATA_HOME")?.join("applications");
    std::fs::create_dir_all(&apps)?;
    std::fs::create_dir_all(&data)?;
    let icon = data.join("captions.svg");
    std::fs::write(&icon, include_bytes!("../captions.svg"))?;
    let bin = std::env::current_exe()?;
    let entry = format!(
        r#"[Desktop Entry]
Type=Application
Name=Live Captions
Name[es]=Subtítulos en vivo
Comment=Transcribe and translate your speech locally
Comment[es]=Transcribe y traduce tu voz en este equipo
Exec="{}" gui
Icon={}
Categories=AudioVideo;Accessibility;
Terminal=false
"#,
        bin.display(),
        icon.display()
    );
    std::fs::write(
        apps.join("io.github.nglmercer.SubtitleOverlay.desktop"),
        entry,
    )?;
    Ok(())
}
