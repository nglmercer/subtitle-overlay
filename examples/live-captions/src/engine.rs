use crate::{
    audio::{self, Segment},
    config::Config,
    translate::{self, Translator},
};
use anyhow::Result;
use parakeet_rs::{ExecutionConfig, ParakeetTDT, Transcriber};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc,
    },
    thread,
    time::{Duration, Instant},
};
use whatlang::{detect, Lang};

#[derive(Debug)]
pub enum Event {
    Progress(bool, String, Option<f64>),
    Original(u64, String, bool, Option<&'static str>),
    Translated(u64, String),
    End(Result<()>),
}
pub struct Session {
    pub rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release)
    }
}

fn reliable(text: &str) -> Option<Lang> {
    if text.split_whitespace().count() < 3 {
        return None;
    }
    detect(text).filter(|i| i.is_reliable()).map(|i| i.lang())
}
fn route(text: &str, earlier: Option<Lang>) -> Option<&'static str> {
    let lang = reliable(text)?;
    if earlier.is_some_and(|l| l != lang) {
        return None;
    }
    let words = text.split_whitespace().collect::<Vec<_>>();
    if words
        .windows(5)
        .any(|w| reliable(&w.join(" ")).is_some_and(|l| l != lang))
    {
        return None;
    }
    match lang {
        Lang::Spa => Some("es-en"),
        Lang::Eng => Some("en-es"),
        _ => None,
    }
}
fn progress(tx: &Sender<Event>, speech: bool, s: impl Into<String>, p: Option<f64>) {
    let _ = tx.send(Event::Progress(speech, s.into(), p));
}

impl Session {
    pub fn start(cfg: Config, path: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let abort = stop.clone();
        thread::spawn(move || {
            let result = run(cfg, path, &tx, &abort);
            let _ = tx.send(Event::End(result));
        });
        Self { rx, stop }
    }
}
struct Request {
    direction: &'static str,
    id: u64,
    text: String,
    deadline: Instant,
}

fn run(cfg: Config, file: Option<PathBuf>, tx: &Sender<Event>, stop: &AtomicBool) -> Result<()> {
    let active = || !stop.load(Ordering::Acquire);
    progress(tx, true, "Cargando Fluid Speech", None);
    crate::models::check(&cfg.models, "onnx/fluid/")?;
    let env = translate::runtime()?;
    let threads = |n| {
        ExecutionConfig::new()
            .with_environment(env.clone())
            .with_intra_threads(n)
    };
    let mut fluid = ParakeetTDT::from_pretrained_with_joint_config(
        cfg.models.join("onnx/fluid"),
        Some(threads(
            std::env::var("FLUID_THREADS")
                .ok()
                .and_then(|n| n.parse().ok())
                .unwrap_or_else(|| {
                    std::thread::available_parallelism().map_or(2, |n| n.get().min(6))
                })
                .clamp(1, 12),
        )),
        Some(threads(1)),
    )?;
    progress(tx, true, "Fluid Speech listo", Some(1.));
    if !active() {
        return Ok(());
    }
    let pending = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<()> {
        let (send_mt, mt) = mpsc::sync_channel::<Request>(2);
        let translating = cfg.mode != "original";
        let mt_env = &env;
        let mt_cfg = &cfg;
        let worker = scope.spawn(move || {
            let cfg = mt_cfg;
            let env = mt_env;
            let mut pair = Vec::new();
            if translating {
                for direction in ["es-en", "en-es"] {
                    if !active() {
                        return;
                    }
                    progress(tx, false, format!("Cargando {direction}"), None);
                    match Translator::open(env, &cfg.models, &cfg.model, direction) {
                        Ok(model) => pair.push((direction, model)),
                        Err(e) => progress(tx, false, format!("Sin {direction} · {e}"), Some(0.)),
                    }
                }
            }
            let ready = match pair.len() {
                2 => "Ambos sentidos listos",
                1 => "Un sentido disponible",
                _ if translating => "Faltan modelos · se mostrará el original",
                _ => "Solo original",
            };
            progress(tx, false, ready, Some(pair.len() as f64 / 2.));
            for req in mt {
                if !active() {
                    return;
                }
                if Instant::now() >= req.deadline {
                    continue;
                }
                if let Some((direction, model)) = pair.iter_mut().find(|(d, _)| *d == req.direction)
                {
                    progress(tx, false, format!("Traduciendo {direction}"), None);
                    let start = Instant::now();
                    match model.translate(&req.text) {
                        Ok(t) if !t.trim().is_empty() && Instant::now() < req.deadline => {
                            let _ = tx.send(Event::Translated(req.id, t));
                            progress(
                                tx,
                                false,
                                format!("{direction} · {} ms", start.elapsed().as_millis()),
                                Some(1.),
                            );
                        }
                        _ => progress(tx, false, "Se conserva el original", Some(0.)),
                    }
                }
            }
        });
        let (send_audio, audio) = mpsc::sync_channel::<Segment>(2);
        let env = &env;
        let cfg = &cfg;
        let outstanding = &pending;
        let capture = scope.spawn(move || {
            let mut deliver = |segment: Segment| {
                if !active() {
                    return false;
                }
                if segment.complete {
                    outstanding.fetch_add(1, Ordering::AcqRel);
                    return send_audio.send(segment).is_ok();
                }
                if outstanding
                    .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Relaxed)
                    .is_ok()
                    && send_audio.try_send(segment).is_err()
                {
                    outstanding.fetch_sub(1, Ordering::AcqRel);
                }
                true
            };
            audio::capture(env, cfg, file.as_deref(), active, &mut deliver, |s| {
                progress(tx, true, s, Some(1.))
            })
        });
        let mut id = 1;
        let mut previous = None;
        let mut mixed = false;
        let mut failure = None;
        for segment in audio.iter() {
            if !active() {
                break;
            }
            if !segment.complete && pending.load(Ordering::Acquire) > 1 {
                pending.fetch_sub(1, Ordering::Release);
                continue;
            }
            progress(
                tx,
                true,
                if segment.complete {
                    "Transcribiendo"
                } else {
                    "Avance de voz"
                },
                None,
            );
            let start = Instant::now();
            let text = match fluid.transcribe_samples(segment.pcm, 16000, 1, None) {
                Ok(t) => t.text.trim().to_string(),
                Err(e) => {
                    stop.store(true, Ordering::Release);
                    failure = Some(e);
                    break;
                }
            };
            pending.fetch_sub(1, Ordering::Release);
            progress(
                tx,
                true,
                format!("Fluid · {} ms", start.elapsed().as_millis()),
                Some(1.),
            );
            if let Some(lang) = reliable(&text) {
                mixed |= previous.is_some_and(|p| p != lang);
                previous = Some(lang);
            }
            let direction = if segment.complete && translating && !mixed {
                route(&text, previous)
            } else {
                None
            };
            if !text.is_empty() {
                let _ = tx.send(Event::Original(
                    id,
                    text.clone(),
                    segment.complete,
                    direction,
                ));
                if let Some(direction) = direction {
                    let req = Request {
                        id,
                        direction,
                        text,
                        deadline: Instant::now() + Duration::from_millis(cfg.ttl_ms),
                    };
                    if send_mt.try_send(req).is_err() {
                        progress(tx, false, "Cola llena · solo original", Some(0.));
                    }
                }
            }
            if segment.complete {
                id += 1;
                previous = None;
                mixed = false;
            }
        }
        drop(audio);
        drop(send_mt);
        capture
            .join()
            .map_err(|_| anyhow::anyhow!("audio detenido"))??;
        worker
            .join()
            .map_err(|_| anyhow::anyhow!("traductor detenido"))?;
        if let Some(e) = failure {
            return Err(e.into());
        }
        Ok(())
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn routes() {
        let cases = [
            (
                "Buenos días a todos, hoy estamos hablando en español y queremos probar los subtítulos.",
                Some("es-en"),
            ),
            (
                "Good morning everyone. Today we are speaking English and testing the subtitles.",
                Some("en-es"),
            ),
            (
                "Bonjour à tous, aujourd'hui nous parlons français et nous allons tester les sous titres.",
                None,
            ),
            ("Nós estamos falando português durante a transmissão de hoje.", None),
            ("No", None),
            ("Alex Morgan", None),
            (
                "Estamos haciendo la prueba del micrófono and now we are going to speak English",
                None,
            ),
        ];
        for (s, expected) in cases {
            assert_eq!(route(s, None), expected, "{s} {:?}", detect(s));
        }
        assert_eq!(
            route(
                "Today we are speaking English and testing the subtitles.",
                Some(Lang::Spa)
            ),
            None
        );
    }
}

#[cfg(test)]
mod evaluation {
    use super::*;
    #[test]
    #[ignore = "requires local Fluid ONNX files and FLUID_EVAL_DIR with labelled WAV files"]
    fn labelled() -> Result<()> {
        let folder = PathBuf::from(std::env::var("FLUID_EVAL_DIR")?);
        let rows: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(folder.join("manifest.json"))?)?;
        let env = translate::runtime()?;
        let cfg = Config::default();
        let threads = |n| {
            ExecutionConfig::new()
                .with_environment(env.clone())
                .with_intra_threads(n)
        };
        let mut fluid = ParakeetTDT::from_pretrained_with_joint_config(
            cfg.models.join("onnx/fluid"),
            Some(threads(6)),
            Some(threads(1)),
        )?;
        let (mut es_en, mut accepted, mut other, mut wrong) = (0, 0, 0, 0);
        for (idx, row) in rows.iter().enumerate() {
            let lang = row["lang"].as_str().unwrap();
            let result = fluid.transcribe_file(folder.join(row["file"].as_str().unwrap()), None)?;
            let decision = route(&result.text, None);
            if matches!(lang, "es" | "en") {
                es_en += 1;
                if decision.is_some_and(|r| r.starts_with(lang)) {
                    accepted += 1
                }
            } else {
                other += 1;
            }
            if decision.is_some_and(|r| !r.starts_with(lang)) {
                wrong += 1;
                eprintln!("wrong {idx} {lang} {decision:?}");
            }
            if (idx + 1) % 6 == 0 {
                eprintln!(
                    "clips {} · es/en {accepted}/{es_en} · others {other} · wrong {wrong}",
                    idx + 1
                );
            }
        }
        assert!(accepted > 0);
        assert_eq!(wrong, 0);
        Ok(())
    }
}
