mod translation;
mod warm;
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
pub use warm::Cache;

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
            Self::Reconnecting => tr("Reconnecting audio", "Reconectando audio").into(),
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
    Speaker(u64, String),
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
            ttl: cfg.translation_budget_ms().into(),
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
        self.settings
            .ttl
            .store(cfg.translation_budget_ms(), Ordering::Release);
        self.settings
            .interval
            .store(cfg.partial_interval(), Ordering::Release);
        *self.settings.translation.lock().unwrap() =
            (cfg.mode != "original").then(|| cfg.model.clone());
    }
    pub fn start(cfg: Config, path: Option<PathBuf>) -> Self {
        Self::start_cached(cfg, path, None)
    }
    pub fn start_cached(cfg: Config, path: Option<PathBuf>, cache: Option<Cache>) -> Self {
        let (tx, rx) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let abort = stop.clone();
        let settings = Arc::new(Settings::new(&cfg));
        let live = settings.clone();
        let job = thread::spawn(move || {
            let execute =
                |engines: &mut warm::Engines| run(&cfg, path, &tx, &abort, &live, engines);
            let result = if let Some(cache) = cache {
                cache.with_models(&cfg, &abort, execute)
            } else {
                execute(&mut warm::Engines::default())
            };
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
type Route = std::result::Result<(&'static str, Option<String>), &'static str>;

fn resolve_target(settings: &crate::config::Translation, detect: impl FnOnce() -> Route) -> Route {
    if !settings.bilingual() {
        // Neither the fastText veto nor the ES/EN dictionary applies here.
        let (code, _) = crate::config::target_language(&settings.target_lang).ok_or(tr(
            "Unknown target language",
            "Idioma de destino desconocido",
        ))?;
        return Ok((code, None));
    }
    let (pair, direct) = detect()?;
    if settings.route_target(pair).is_none() {
        return Err(tr(
            "Already in target language",
            "Ya está en el idioma de destino",
        ));
    }
    Ok((pair, direct))
}

struct Request {
    direction: &'static str,
    id: u64,
    text: String,
    deadline: Instant,
}

// Keep lossless backpressure for finals while allowing Stop to release the
// audio source even if the recognizer is still loading or stalled.
fn send_final<T>(tx: &mpsc::SyncSender<T>, mut segment: T, active: impl Fn() -> bool) -> bool {
    while active() {
        match tx.try_send(segment) {
            Ok(()) => return true,
            Err(mpsc::TrySendError::Disconnected(_)) => return false,
            Err(mpsc::TrySendError::Full(s)) => {
                segment = s;
                thread::sleep(Duration::from_millis(4));
            }
        }
    }
    false
}

fn run(
    cfg: &Config,
    file: Option<PathBuf>,
    tx: &Sender<Event>,
    stop: &AtomicBool,
    live: &Settings,
    engines: &mut warm::Engines,
) -> Result<()> {
    let active = || !stop.load(Ordering::Acquire);
    if !active() {
        return Ok(());
    }
    progress(
        tx,
        true,
        tr("Loading Fluid Speech", "Cargando Fluid Speech"),
        None,
    );
    let env = translate::runtime()?;
    let pending = AtomicUsize::new(0);
    let capture_failed = AtomicBool::new(false);
    thread::scope(|scope| -> Result<()> {
        let (send_mt, mt) = mpsc::sync_channel::<Request>(2);

        let warm::Engines {
            gpu,
            cpu,
            speech_revision,
            translation,
        } = engines;
        let worker =
            scope.spawn(|| translation::serve(&env, cfg, live, tx, mt, active, translation));
        // Start segmentation while the large models are still loading. The
        // bounded channel holds at most two complete utterances. An early
        // return from startup must stop capture even in complete silence.
        struct Cancel<'a>(&'a AtomicBool);
        impl Drop for Cancel<'_> {
            fn drop(&mut self) {
                self.0.store(true, Ordering::Release);
            }
        }
        let _cancel = Cancel(stop);
        let (send_audio, audio) = mpsc::sync_channel::<(bool, Segment)>(2);
        let (jobs, requests) = mpsc::sync_channel::<(u64, Vec<f32>)>(2);
        let speaker_worker = if cfg.diarize() {
            let mut extractor = crate::speaker::Extractor::open(cfg, &env)?;
            let mut cluster = crate::speaker::Cluster::load(cfg)?;
            Some(scope.spawn(move || {
                for (id, pcm) in requests {
                    if !active() {
                        break;
                    }
                    match extractor
                        .segment(&pcm)
                        .and_then(|v| cluster.assign(cfg, v, pcm.len()))
                    {
                        Ok(label) => {
                            let _ = tx.send(Event::Speaker(id, label));
                        }
                        Err(e) => progress(tx, true, format!("Speaker: {e}"), None),
                    }
                }
            }))
        } else {
            None
        };

        let env = &env;
        let outstanding = &pending;
        let replay = file.is_some();
        let both = cfg.input.source == "both";
        let mut captures = Vec::new();
        let capture_failed = &capture_failed;
        for remote in [false, true] {
            if !both && remote != (cfg.input.source == "system") {
                continue;
            }
            let send_audio = send_audio.clone();
            let file = file.as_deref();
            let mut input = cfg.clone();
            input.input.source = if remote { "system" } else { "mic" }.into();
            captures.push(scope.spawn(move || {
                let active = || active() && !capture_failed.load(Ordering::Acquire);
                let mut deliver = |segment: Segment| {
                    if !active() {
                        return false;
                    }
                    if segment.complete {
                        outstanding.fetch_add(1, Ordering::AcqRel);
                        return send_final(&send_audio, (remote, segment), active);
                    }
                    if outstanding
                        .compare_exchange(0, 1, Ordering::AcqRel, Ordering::Relaxed)
                        .is_ok()
                        && send_audio.try_send((remote, segment)).is_err()
                    {
                        outstanding.fetch_sub(1, Ordering::AcqRel);
                    }
                    true
                };
                let result = audio::capture(
                    env,
                    &input,
                    file,
                    &live.interval,
                    active,
                    &mut deliver,
                    |s| {
                        let _ = tx.send(Event::Speech(s));
                    },
                );
                if result.is_err() {
                    capture_failed.store(true, Ordering::Release);
                }
                result
            }));
        }
        drop(send_audio);
        let fallback = |err: &anyhow::Error| {
            let _ = tx.send(Event::Speech(SpeechStatus::CpuFallback(err.to_string())));
        };
        if !active() {
            return Ok(());
        }
        if cfg.speech_device == "vulkan" && gpu.is_none() {
            progress(tx, true, tr("Preparing Vulkan", "Preparando Vulkan"), None);
            match crate::vulkan::Worker::start() {
                Ok(worker) => {
                    *cpu = None;
                    *gpu = Some(worker);
                    *speech_revision = crate::vulkan::revision();
                }
                Err(err) => fallback(&err),
            }
        }
        if !active() {
            return Ok(());
        }
        if gpu.is_none() && cpu.is_none() {
            *cpu = Some(crate::speech::load(cfg, env)?);
            *speech_revision = crate::models::Revision::of(&cfg.models, "onnx/fluid/");
        }
        let backend = |using_gpu| if using_gpu { "Vulkan" } else { "CPU" };
        let _ = tx.send(Event::Speech(SpeechStatus::Ready(backend(gpu.is_some()))));
        if !active() {
            return Ok(());
        }
        let detector = std::cell::OnceCell::new();
        let detector = || detector.get_or_init(|| Detector::load(&cfg.models).unwrap_or_default());
        // Odd/even keys keep partial revisions and late replies on their source.
        let mut ids = [1, if both { 2 } else { 1 }];
        let mut history = [(None, false); 2];
        let mut failure = None;
        for (remote, segment) in audio.iter() {
            let lane = usize::from(remote);
            let id = ids[lane];
            let (mut previous, mut mixed) = history[lane];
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
            if remote
                && segment.complete
                && cfg.diarize()
                && jobs.try_send((id, segment.pcm.clone())).is_err()
            {
                progress(tx, true, "Speaker queue full", None);
            }
            let start = Instant::now();
            let outcome = (|| -> Result<String> {
                if let Some(worker) = gpu.as_mut() {
                    match worker.transcribe(&segment.pcm) {
                        Ok(text) => return Ok(text),
                        Err(err) => {
                            *gpu = None;
                            if !active() {
                                return Ok(String::new());
                            }
                            fallback(&err);
                            *cpu = Some(crate::speech::load(cfg, env)?);
                            *speech_revision =
                                crate::models::Revision::of(&cfg.models, "onnx/fluid/");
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
                    match resolve_target(&cfg.translation, || {
                        detector().resolve(&text, previous, mixed)
                    }) {
                        Ok((pair, translated)) => {
                            direction = Some(pair);
                            direct = translated;
                        }
                        Err(reason) => progress(tx, false, reason, Some(0.)),
                    }
                } else if !segment.complete && live.model().is_some() && cfg.translation.bilingual()
                {
                    if let Some(lang) = detector().partial(&text) {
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
                ids[lane] += if both { 2 } else { 1 };
                history[lane] = (None, false);
            } else {
                history[lane] = (previous, mixed);
            }
        }
        drop(audio);
        drop(send_mt);
        drop(jobs);
        for capture in captures {
            capture
                .join()
                .map_err(|_| anyhow::anyhow!(tr("Audio stopped", "Audio detenido")))??;
        }
        if let Some(worker) = speaker_worker {
            worker
                .join()
                .map_err(|_| anyhow::anyhow!("Speaker worker stopped"))?;
        }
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
    fn target_routing() -> Result<()> {
        let mut cfg = Config::parse("translation.engine='hymt'")?;
        let detect = || Ok(("es-en", Some("Hello".to_owned())));
        assert_eq!(resolve_target(&cfg.translation, detect), detect());
        cfg.translation.target_lang = "es".into();
        assert!(resolve_target(&cfg.translation, detect).is_err());
        cfg.translation.target_lang = "fr".into();
        assert_eq!(
            resolve_target(&cfg.translation, || panic!("ES/EN detector called")),
            Ok(("fr", None))
        );
        Ok(())
    }

    #[test]
    fn full_queue_still_observes_stop() {
        let (tx, rx) = mpsc::sync_channel(1);
        let phrase = || Segment {
            pcm: vec![0.; 512],
            complete: true,
        };
        assert!(send_final(&tx, phrase(), || true));
        let attempts = AtomicUsize::new(0);
        assert!(!send_final(&tx, phrase(), || attempts
            .fetch_add(1, Ordering::Relaxed)
            < 2));
        assert_eq!(attempts.load(Ordering::Relaxed), 3);
        assert!(rx.try_recv().is_ok());
        drop(rx);
        assert!(!send_final(&tx, phrase(), || true));
    }

    #[test]
    #[ignore = "requires prepared models, ONNX Runtime and an ES/EN/FR CAPTIONS_WAV"]
    fn restart_translation_only() -> Result<()> {
        let path = PathBuf::from(std::env::var("CAPTIONS_WAV")?);
        let cfg = Config {
            mode: "translation".into(),
            speech_device: "cpu".into(),
            ..Config::default()
        };
        let cache = Cache::default();
        let mut reference = None;
        for pass in 0..3 {
            let mut outputs = Vec::new();
            let start = Instant::now();
            let session = Session::start_cached(
                cfg.clone(),
                Some(path.clone()),
                (pass < 2).then(|| cache.clone()),
            );
            let mut captions = Vec::new();
            let mut ready = [false; 2];
            let mut reported = false;
            loop {
                match session.rx.recv_timeout(Duration::from_secs(60))? {
                    Event::Speech(SpeechStatus::Ready("CPU")) => ready[0] = true,
                    Event::Models {
                        enabled: true,
                        count: 2,
                    } => ready[1] = true,
                    Event::Translated(id, text) => {
                        let caption = cfg.caption(
                            &id.to_string(),
                            "source",
                            Some(&text),
                            Duration::from_secs(5),
                        )?;
                        assert_eq!(caption.text, text);
                        outputs.push((id, text));
                        captions.push(id);
                    }
                    Event::Original(3, text, true, None) => {
                        let caption = cfg.caption("3", &text, None, Duration::from_secs(5))?;
                        assert_eq!(caption.text, text);
                        outputs.push((3, text));
                        captions.push(3);
                    }
                    Event::End(result) => {
                        result?;
                        break;
                    }
                    _ => {}
                }
                if !reported && ready == [true, true] {
                    println!("pass={pass} both_ready_ms={}", start.elapsed().as_millis());
                    reported = true;
                }
            }
            assert!(reported);
            captions.sort_unstable();
            assert_eq!(captions, [1, 2, 3]);
            outputs.sort();
            assert_eq!(&outputs, reference.get_or_insert_with(|| outputs.clone()));
            if pass < 2 {
                let mut check = cfg.clone();
                if pass == 1 {
                    check.model = "small".into();
                }
                cache.with_models(&check, &AtomicBool::new(false), |loaded| {
                    assert!(loaded.cpu.is_some());
                    assert_eq!(
                        loaded.translation.models.len(),
                        if pass == 0 { 2 } else { 0 }
                    );
                    Ok(())
                })?;
            }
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
