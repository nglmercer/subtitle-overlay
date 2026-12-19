mod translation;
use crate::{
    audio::{self, Segment},
    config::Config,
    i18n::tr,
    language::Detector,
    translate,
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

/// The UI responds to phase changes independently of localized labels.
#[derive(Debug)]
pub enum SpeechStatus {
    Ready(&'static str),
    CpuFallback(String),
    Listening,
    Reconnecting,
}

impl SpeechStatus {
    pub fn message(&self) -> String {
        match self {
            Self::Ready(device) => format!("Fluid {device} {}", tr("ready", "listo")),
            Self::CpuFallback(reason) => format!(
                "{} ({reason})",
                tr(
                    "Vulkan unavailable · switching to CPU",
                    "Vulkan no disponible · cambiando a CPU"
                )
            ),
            Self::Listening => tr("Listening", "Escuchando").into(),
            Self::Reconnecting => tr("Reconnecting microphone", "Reconectando micrófono").into(),
        }
    }

    pub fn fraction(&self) -> Option<f64> {
        match self {
            Self::Ready(_) | Self::Listening => Some(1.),
            Self::CpuFallback(_) | Self::Reconnecting => None,
        }
    }
}

pub fn model_status(enabled: bool, count: usize) -> &'static str {
    match count {
        2 => tr("Both directions ready", "Ambos sentidos listos"),
        1 => tr("One direction available", "Un sentido disponible"),
        _ if enabled => tr(
            "Models missing · original only",
            "Faltan modelos · solo original",
        ),
        _ => tr("Original only", "Solo original"),
    }
}

#[derive(Debug)]
pub enum Event {
    Speech(SpeechStatus),
    Models { enabled: bool, count: usize },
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
    #[cfg(feature = "desktop")]
    job: thread::JoinHandle<()>,
}
impl Drop for Session {
    fn drop(&mut self) {
        self.cancel()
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
    pub fn cancel(&self) {
        self.stop.store(true, Ordering::Release);
    }
    #[cfg(feature = "desktop")]
    pub fn finished(&self) -> bool {
        self.job.is_finished()
    }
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
        let job = thread::spawn(move || {
            let result = run(cfg, path, &tx, &abort, &live);
            let _ = tx.send(Event::End(result));
        });
        #[cfg(not(feature = "desktop"))]
        drop(job);
        Self {
            #[cfg(feature = "desktop")]
            job,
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
    progress(
        tx,
        true,
        tr("Loading Fluid Speech", "Cargando Fluid Speech"),
        None,
    );
    let env = translate::runtime()?;
    let pending = AtomicUsize::new(0);
    thread::scope(|scope| -> Result<()> {
        let (send_mt, mt) = mpsc::sync_channel::<Request>(2);

        let worker = scope.spawn(|| translation::serve(&env, &cfg, live, tx, mt, active));
        let mut gpu = None;
        let mut cpu = None;
        let fallback = |err: &anyhow::Error| {
            let _ = tx.send(Event::Speech(SpeechStatus::CpuFallback(err.to_string())));
        };
        if cfg.speech_device == "vulkan" {
            crate::models::check(&cfg.models, "onnx/fluid/silero_vad.onnx")?;
            progress(tx, true, tr("Preparing Vulkan", "Preparando Vulkan"), None);
            match crate::vulkan::Worker::start() {
                Ok(worker) => gpu = Some(worker),
                Err(err) => fallback(&err),
            }
        }
        if gpu.is_none() {
            cpu = Some(crate::speech::load(&cfg, &env)?);
        }
        let backend = |using_gpu| if using_gpu { "Vulkan" } else { "CPU" };
        let _ = tx.send(Event::Speech(SpeechStatus::Ready(backend(gpu.is_some()))));
        if !active() {
            return Ok(());
        }
        let (send_audio, audio) = mpsc::sync_channel::<Segment>(2);
        let env = &env;
        let cfg = &cfg;
        let outstanding = &pending;
        let replay = file.is_some();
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
                |s| {
                    let _ = tx.send(Event::Speech(s));
                },
            )
        });
        let detector = Detector::load(&cfg.models).unwrap_or_default();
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
                    tr("Transcribing", "Transcribiendo")
                } else {
                    tr("Partial transcript", "Avance de voz")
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
                            let _ = tx.send(Event::Speech(SpeechStatus::Ready("CPU")));
                        }
                    }
                }
                let engine = cpu.as_mut().ok_or_else(|| {
                    anyhow::anyhow!(tr(
                        "Speech engine unavailable",
                        "Motor de voz no disponible"
                    ))
                })?;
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
                    "Fluid {} · {} ms",
                    backend(gpu.is_some()),
                    start.elapsed().as_millis()
                ),
                Some(1.),
            );
            if !text.is_empty() {
                let mut direction = None;
                let mut direct = None;
                if segment.complete && live.model().is_some() {
                    match detector.resolve(&text, previous, mixed) {
                        Ok((pair, translated)) => {
                            direction = Some(pair);
                            direct = translated;
                        }
                        Err(reason) => progress(tx, false, reason, Some(0.)),
                    }
                } else if !segment.complete {
                    if let Some(lang) = detector.partial(&text) {
                        mixed |= previous.is_some_and(|p| p != lang);
                        previous = Some(lang);
                    }
                }
                let _ = tx.send(Event::Original(
                    id,
                    text.clone(),
                    segment.complete,
                    direction,
                ));
                if let Some(direction) = direction {
                    if let Some(translated) = direct {
                        let _ = tx.send(Event::Translated(id, translated));
                        progress(
                            tx,
                            false,
                            format!("{direction} · {}", tr("Dictionary", "Diccionario")),
                            Some(1.),
                        );
                    } else {
                        let req = Request {
                            id,
                            direction,
                            text,
                            deadline: Instant::now()
                                + Duration::from_millis(live.ttl.load(Ordering::Acquire)),
                        };
                        if replay {
                            send_mt.send(req).map_err(|_| {
                                anyhow::anyhow!(tr(
                                    "Translation worker stopped",
                                    "Traductor detenido"
                                ))
                            })?;
                        } else if send_mt.try_send(req).is_err() {
                            let _ = tx.send(Event::Fallback(id));
                            progress(
                                tx,
                                false,
                                tr("Queue full · original only", "Cola llena · solo original"),
                                Some(0.),
                            );
                        }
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
            .map_err(|_| anyhow::anyhow!(tr("Audio stopped", "Audio detenido")))??;
        worker
            .join()
            .map_err(|_| anyhow::anyhow!(tr("Translation worker stopped", "Traductor detenido")))?;
        if let Some(e) = failure {
            return Err(e);
        }
        Ok(())
    })
}
#[cfg(test)]
mod evaluation {
    use super::*;

    #[test]
    #[ignore = "requires prepared models, ONNX Runtime and an ES/EN/FR CAPTIONS_WAV"]
    fn restart_translation_only() -> Result<()> {
        let path = PathBuf::from(std::env::var("CAPTIONS_WAV")?);
        let cfg = Config {
            mode: "translation".into(),
            speech_device: "cpu".into(),
            ..Config::default()
        };
        for _ in 0..2 {
            let session = Session::start(cfg.clone(), Some(path.clone()));
            let mut captions = Vec::new();
            loop {
                match session.rx.recv_timeout(Duration::from_secs(60))? {
                    Event::Translated(id, text) => {
                        let caption = cfg.caption(
                            &id.to_string(),
                            "source",
                            Some(&text),
                            Duration::from_secs(5),
                        )?;
                        assert_eq!(caption.text, text);
                        captions.push(id);
                    }
                    Event::Original(3, text, true, None) => {
                        let caption = cfg.caption("3", &text, None, Duration::from_secs(5))?;
                        assert_eq!(caption.text, text);
                        captions.push(3);
                    }
                    Event::End(result) => {
                        result?;
                        break;
                    }
                    _ => {}
                }
            }
            captions.sort_unstable();
            assert_eq!(captions, [1, 2, 3]);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires local Fluid ONNX files and FLUID_EVAL_DIR with labelled WAV files"]
    fn labelled() -> Result<()> {
        let folder = PathBuf::from(std::env::var("FLUID_EVAL_DIR")?);
        let rows: Vec<serde_json::Value> =
            serde_json::from_slice(&std::fs::read(folder.join("manifest.json"))?)?;
        let env = translate::runtime()?;
        let cfg = Config::default();
        let detector = Detector::load(&cfg.models)?;
        let mut fluid = crate::speech::load(&cfg, &env)?;
        let (mut es_en, mut accepted, mut other, mut wrong) = (0, 0, 0, 0);
        for (idx, row) in rows.iter().enumerate() {
            let lang = row["lang"].as_str().unwrap();
            let result = fluid.transcribe_file(folder.join(row["file"].as_str().unwrap()), None)?;
            let decision = detector
                .resolve(&result.text, None, false)
                .ok()
                .map(|r| r.0);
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
