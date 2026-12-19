use crate::{
    audio::{self, Segment},
    config::Config,
    translate::{self, Translator},
};
use anyhow::Result;
use parakeet_rs::Transcriber;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
        Arc, Mutex,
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
    Fallback(u64),
    End(Result<()>),
}
pub struct Session {
    pub rx: Receiver<Event>,
    stop: Arc<AtomicBool>,
    #[cfg(feature = "desktop")]
    settings: Arc<Settings>,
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

struct Settings {
    translation: Mutex<Option<String>>,
    interval: std::sync::atomic::AtomicU64,
    ttl: std::sync::atomic::AtomicU64,
}
impl Settings {
    fn new(cfg: &Config) -> Self {
        Self {
            translation: Mutex::new((cfg.mode != "original").then(|| cfg.model.clone())),
            interval: cfg.partial_interval().into(),
            ttl: cfg.ttl_ms.into(),
        }
    }
    fn model(&self) -> Option<String> {
        self.translation.lock().unwrap().clone()
    }
}
impl Session {
    #[cfg(feature = "desktop")]
    pub fn update(&self, cfg: &Config) {
        self.settings.ttl.store(cfg.ttl_ms, Ordering::Release);
        self.settings
            .interval
            .store(cfg.partial_interval(), Ordering::Release);
        *self.settings.translation.lock().unwrap() =
            (cfg.mode != "original").then(|| cfg.model.clone());
    }
    pub fn start(cfg: Config, path: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let abort = stop.clone();
        let settings = Arc::new(Settings::new(&cfg));
        let live = settings.clone();
        thread::spawn(move || {
            let result = run(cfg, path, &tx, &abort, &live);
            let _ = tx.send(Event::End(result));
        });
        Self {
            rx,
            stop,
            #[cfg(feature = "desktop")]
            settings,
        }
    }
}
struct Request {
    direction: &'static str,
    id: u64,
    text: String,
    deadline: Instant,
}

fn run(
    cfg: Config,
    file: Option<PathBuf>,
    tx: &Sender<Event>,
    stop: &AtomicBool,
    live: &Settings,
) -> Result<()> {
    let active = || !stop.load(Ordering::Acquire);
    progress(tx, true, "Cargando Fluid Speech", None);
    let env = translate::runtime()?;
    let mut gpu = None;
    let mut cpu = None;
    let fallback = |err: &anyhow::Error| {
        progress(
            tx,
            true,
            format!("Vulkan falló · se usará CPU ({err})"),
            None,
        )
    };
    if cfg.speech_device == "vulkan" {
        crate::models::check(&cfg.models, "onnx/fluid/silero_vad.onnx")?;
        progress(tx, true, "Preparando Vulkan", None);
        match crate::vulkan::Worker::start() {
            Ok(worker) => gpu = Some(worker),
            Err(err) => fallback(&err),
        }
    }
    if gpu.is_none() {
        cpu = Some(crate::speech::load(&cfg, &env)?);
    }
    let label = |using_gpu| {
        if using_gpu {
            "Fluid Vulkan"
        } else {
            "Fluid CPU"
        }
    };
    progress(
        tx,
        true,
        format!("{} listo", label(gpu.is_some())),
        Some(1.),
    );
    if !active() {
        return Ok(());
    }
    let pending = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<()> {
        let (send_mt, mt) = mpsc::sync_channel::<Request>(2);

        let mt_env = &env;
        let mt_cfg = &cfg;
        let worker = scope.spawn(move || {
            let cfg = mt_cfg;
            let env = mt_env;
            let mut pair = Vec::new();
            let mut loaded = None;
            let mut initialized = false;
            while active() {
                let target = live.model();
                if !initialized || loaded != target {
                    initialized = true;
                    pair.clear();
                    loaded = target;
                    if let Some(name) = &loaded {
                        for direction in ["es-en", "en-es"] {
                            if !active() {
                                return;
                            }
                            progress(tx, false, format!("Cargando {name} · {direction}"), None);
                            match Translator::open(env, &cfg.models, name, direction) {
                                Ok(model) => pair.push((direction, model)),
                                Err(e) => {
                                    progress(tx, false, format!("Sin {direction} · {e}"), Some(0.))
                                }
                            }
                        }
                    }
                    let ready = match pair.len() {
                        2 => "Ambos sentidos listos",
                        1 => "Un sentido disponible",
                        _ if loaded.is_some() => "Faltan modelos · se mostrará el original",
                        _ => "Solo original",
                    };
                    progress(tx, false, ready, Some(pair.len() as f64 / 2.));
                }
                let req = match mt.recv_timeout(Duration::from_millis(100)) {
                    Ok(request) => request,
                    Err(mpsc::RecvTimeoutError::Timeout) => continue,
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                };
                if !active() {
                    return;
                }
                if loaded != live.model() {
                    let _ = tx.send(Event::Fallback(req.id));
                    continue;
                }
                if Instant::now() >= req.deadline {
                    continue;
                }
                if let Some((direction, model)) = pair.iter_mut().find(|(d, _)| *d == req.direction)
                {
                    progress(tx, false, format!("Traduciendo {direction}"), None);
                    let start = Instant::now();
                    match model.translate(&req.text) {
                        Ok(t)
                            if !t.trim().is_empty()
                                && Instant::now() < req.deadline
                                && live.model() == loaded =>
                        {
                            let _ = tx.send(Event::Translated(req.id, t));
                            progress(
                                tx,
                                false,
                                format!("{direction} · {} ms", start.elapsed().as_millis()),
                                Some(1.),
                            );
                        }
                        _ => {
                            let _ = tx.send(Event::Fallback(req.id));
                            progress(tx, false, "Se conserva el original", Some(0.));
                        }
                    }
                } else {
                    let _ = tx.send(Event::Fallback(req.id));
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
            audio::capture(
                env,
                cfg,
                file.as_deref(),
                &live.interval,
                active,
                &mut deliver,
                |s| progress(tx, true, s, Some(1.)),
            )
        });
        let mut id = 1;
        let mut previous = None;
        let mut mixed = false;
        let mut failure = None;
        for segment in audio.iter() {
            if !active() {
                break;
            }
            if !segment.complete
                && (pending.load(Ordering::Acquire) > 1
                    || live.interval.load(Ordering::Acquire) == 0)
            {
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
            let outcome = (|| -> Result<String> {
                if let Some(worker) = gpu.as_mut() {
                    match worker.transcribe(&segment.pcm) {
                        Ok(text) => return Ok(text),
                        Err(err) => {
                            gpu = None;
                            fallback(&err);
                            cpu = Some(crate::speech::load(cfg, env)?);
                        }
                    }
                }
                let engine = cpu
                    .as_mut()
                    .ok_or_else(|| anyhow::anyhow!("motor de voz no disponible"))?;
                Ok(engine.transcribe_samples(segment.pcm, 16000, 1, None)?.text)
            })();
            let text = match outcome {
                Ok(t) => t.trim().to_string(),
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
                format!(
                    "{} · {} ms",
                    label(gpu.is_some()),
                    start.elapsed().as_millis()
                ),
                Some(1.),
            );
            if let Some(lang) = reliable(&text) {
                mixed |= previous.is_some_and(|p| p != lang);
                previous = Some(lang);
            }
            let direction = if segment.complete && live.model().is_some() && !mixed {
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
                        deadline: Instant::now()
                            + Duration::from_millis(live.ttl.load(Ordering::Acquire)),
                    };
                    if send_mt.try_send(req).is_err() {
                        let _ = tx.send(Event::Fallback(id));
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
            return Err(e);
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
        let mut fluid = crate::speech::load(&cfg, &env)?;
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
