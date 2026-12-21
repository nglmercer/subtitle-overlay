//! Short-lived desktop cache. It owns initialized engines, never a microphone,
//! caption, queue, VAD state or decoder history. A CLI invocation has no cache.
use crate::{config::Config, models::Revision, translate::Translator, vulkan};
use parakeet_rs::ParakeetTDT;
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const IDLE: Duration = Duration::from_secs(20);

#[derive(Default)]
pub(super) struct Engines {
    pub gpu: Option<vulkan::Worker>,
    pub cpu: Option<ParakeetTDT>,
    pub speech_revision: Option<Revision>,
    pub translation: Pair,
}

#[derive(Default)]
pub(super) struct Pair {
    pub loaded: Option<String>,
    pub models: Vec<(&'static str, Translator)>,
    pub revision: Option<Revision>,
}

impl Engines {
    pub fn check(&mut self, cfg: &Config) {
        if let Some(gpu) = &mut self.gpu {
            if cfg.speech_device != "vulkan"
                || !gpu.alive()
                || self.speech_revision.is_none()
                || self.speech_revision != vulkan::revision()
            {
                self.gpu = None;
            }
        }
        if self.cpu.is_some()
            && (self.speech_revision.is_none()
                || self.speech_revision != Revision::of(&cfg.models, "onnx/fluid/"))
        {
            self.cpu = None;
        }
        let pair = &mut self.translation;
        if cfg.translation.hymt()
            || cfg.mode == "original"
            || pair.loaded.as_ref() != Some(&cfg.model)
            || pair.models.len() != 2
            || pair.revision.is_none()
            || pair.revision != Revision::of(&cfg.models, &format!("hf/{}-", cfg.model))
        {
            *pair = Pair::default();
        }
    }
}

struct Entry {
    root: PathBuf,
    stopped: Instant,
    engines: Box<Engines>,
}

// Only worker threads wait for this lock. A rapid Stop → Start can take over
// the retiring session's verified models without creating another full copy.
#[derive(Clone, Default)]
pub struct Cache(Arc<Mutex<Option<Entry>>>);

impl Cache {
    pub(super) fn with_models(
        &self,
        cfg: &Config,
        stopped: &std::sync::atomic::AtomicBool,
        run: impl FnOnce(&mut Engines) -> anyhow::Result<()>,
    ) -> anyhow::Result<()> {
        let mut slot = self.0.lock().unwrap_or_else(|err| err.into_inner());
        if stopped.load(std::sync::atomic::Ordering::Acquire) {
            return Ok(());
        }
        let mut engines = slot
            .take()
            .filter(|e| e.root == cfg.models && e.stopped.elapsed() < IDLE)
            .map(|e| e.engines)
            .unwrap_or_default();
        engines.check(cfg);
        run(&mut engines)?;
        *slot = Some(Entry {
            root: cfg.models.clone(),
            stopped: Instant::now(),
            engines,
        });
        Ok(())
    }

    #[cfg(feature = "desktop")]
    pub fn expire(&self) {
        let Ok(mut slot) = self.0.try_lock() else {
            return;
        };
        if slot.as_ref().is_some_and(|e| e.stopped.elapsed() >= IDLE) {
            let idle = slot.take();
            // GPU process teardown and ONNX deallocation can block.
            std::thread::spawn(move || drop(idle));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    #[test]
    fn cancelled_start_leaves_the_slot_alone() -> anyhow::Result<()> {
        let cache = Cache::default();
        let cfg = Config::default();
        cache.with_models(&cfg, &AtomicBool::new(false), |_| Ok(()))?;
        let stamp = cache.0.lock().unwrap().as_ref().unwrap().stopped;
        cache.with_models(&cfg, &AtomicBool::new(true), |_| panic!("cancelled"))?;
        assert_eq!(cache.0.lock().unwrap().as_ref().unwrap().stopped, stamp);
        assert!(cache
            .with_models(&cfg, &AtomicBool::new(false), |_| anyhow::bail!(
                "load failed"
            ))
            .is_err());
        assert!(cache.0.lock().unwrap().is_none());
        Ok(())
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn stale_and_expired_files() -> anyhow::Result<()> {
        let dir = tempfile::tempdir()?;
        let file = dir.path().join("model");
        std::fs::write(&file, b"old")?;
        let read = || Revision::new(dir.path(), [("model", 3)]);
        let before = read().unwrap();
        std::fs::write(dir.path().join("new"), b"new")?;
        std::fs::rename(dir.path().join("new"), &file)?;
        assert_ne!(read().unwrap(), before);
        std::fs::write(&file, b"short")?;
        assert!(read().is_none());
        let cache = Cache::default();
        cache.with_models(&Config::default(), &AtomicBool::new(false), |_| Ok(()))?;
        cache.0.lock().unwrap().as_mut().unwrap().stopped -= IDLE;
        cache.expire();
        assert!(cache.0.lock().unwrap().is_none());
        Ok(())
    }
}
