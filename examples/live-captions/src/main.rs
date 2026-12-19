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
mod language;
mod models;
mod phrases;
mod speech;
mod translate;
#[cfg(feature = "desktop")]
mod tray;
mod vulkan;
use anyhow::{bail, Context, Result};
use config::Config;
use engine::{Event, Session};
use std::{path::PathBuf, time::Duration};

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).collect::<Vec<_>>();
    if args == ["--fluid-vulkan-worker"] {
        return vulkan::serve();
    }
    let mut take = |arg: &str| -> Result<Option<String>> {
        if let Some(i) = args.iter().position(|s| s == arg) {
            args.remove(i);
            anyhow::ensure!(i < args.len(), "Falta valor para {arg}");
            return Ok(Some(args.remove(i)));
        }
        Ok(None)
    };
    let path = take("--config")?
        .map(PathBuf::from)
        .unwrap_or_else(config::path);
    let model = take("--model")?;
    let speech_device = take("--speech-device")?;
    let root = take("--models")?;
    let mode = take("--mode")?;
    let file = take("--file")?.map(PathBuf::from);
    let mic = take("--mic")?;
    let mut flag = |arg: &str| {
        if let Some(i) = args.iter().position(|s| s == arg) {
            args.remove(i);
            true
        } else {
            false
        }
    };
    let headless = flag("--no-overlay");
    let metrics = flag("--metrics");
    let dump = flag("--print-text");
    let no_partials = flag("--no-partials");
    let command = args
        .first()
        .map(String::as_str)
        .unwrap_or(if mic.is_some() || file.is_some() {
            "run"
        } else {
            "gui"
        });
    if command == "--help" || command == "-h" {
        println!("live-captions [gui|prepare|verify|preview|install|translate ROUTE TEXT|--file WAV|--mic default] [--config PATH] [--models PATH] [--model tiny|small|base] [--speech-device cpu|vulkan] [--mode bilingual|original|translation] [--no-partials] [--no-overlay] [--metrics] [--print-text]");
        return Ok(());
    }
    anyhow::ensure!(file.is_none() || mic.is_none(), "Elige una sola fuente");
    anyhow::ensure!(
        args.len() <= 1 || (command == "translate" && args.len() == 3),
        "Argumentos no válidos"
    );
    if command == "gui" {
        #[cfg(feature = "desktop")]
        return desktop::launch(path);
        #[cfg(not(feature = "desktop"))]
        bail!("Compila con la función desktop")
    }
    let mut cfg = Config::load(&path)?;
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
    let capture = mic.is_some();
    if let Some(mic) = mic {
        cfg.mic = mic
    }
    if no_partials {
        cfg.partials = false
    }
    cfg.validate()?;
    match command {
        "install" => install(),
        "prepare" | "verify" => {
            let mut last = usize::MAX;
            models::prepare(&cfg, command == "prepare", |speech, p, label| {
                let pc = (p * 100.) as usize;
                if pc != last {
                    eprintln!(
                        "{} {pc}% · {label}",
                        if speech { "Voz" } else { "Traducción" }
                    );
                    last = pc;
                }
            })
        }
        "translate" => {
            let route = args.get(1).context("es-en o en-es")?;
            anyhow::ensure!(
                matches!(route.as_str(), "es-en" | "en-es"),
                "Dirección no válida"
            );
            let mut mt = translate::Translator::open(
                &translate::runtime()?,
                &cfg.models,
                &cfg.model,
                route,
            )?;
            println!("{}", mt.translate(args.get(2).context("Texto")?)?);
            Ok(())
        }
        "preview" => {
            let mut display = display::Display::default();
            display.preview(&cfg)?;
            std::thread::sleep(Duration::from_millis(cfg.ttl_ms));
            Ok(())
        }
        "run" if file.is_some() || capture => {
            let mut screen = if headless {
                display::Display::default()
            } else {
                display::Display::new(&cfg)?
            };
            let session = Session::start(cfg.clone(), file);
            for event in &session.rx {
                screen.update(&cfg, &event)?;
                match event {
                    Event::Progress(speech, text, fraction) => {
                        if metrics {
                            println!(
                                "{}",
                                serde_json::json!({"engine":if speech{"speech"}else{"translation"},"progress":fraction})
                            );
                        }
                        eprintln!("{} · {text}", if speech { "Voz" } else { "Traducción" })
                    }
                    Event::Original(id, text, done, route) => {
                        if metrics {
                            println!(
                                "{}",
                                serde_json::json!({"id":id,"final":done,"route":route})
                            );
                        }
                        if dump {
                            println!("{text}");
                        }
                    }
                    Event::Translated(id, text) => {
                        if metrics {
                            println!("{}", serde_json::json!({"id":id,"translated":true}));
                        }
                        if dump {
                            println!("{text}");
                        }
                    }
                    Event::Fallback(_) => {}
                    Event::End(r) => {
                        r?;
                        if !headless {
                            std::thread::sleep(Duration::from_millis(cfg.ttl_ms));
                        }
                        return Ok(());
                    }
                }
            }
            bail!("El motor se cerró de forma inesperada")
        }
        _ => bail!("Argumentos no válidos. Consulta --help"),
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
    std::fs::write(apps.join("io.github.nglmercer.SubtitleOverlay.desktop"),format!("[Desktop Entry]\nType=Application\nName=Live Captions\nName[es]=Subtítulos en vivo\nExec=\"{}\" gui\nIcon={}\nCategories=AudioVideo;Accessibility;\nTerminal=false\n",bin.display(),icon.display()))?;
    Ok(())
}
