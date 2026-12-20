use crate::{config::Config, engine::Event};
use anyhow::Result;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use subtitle_overlay::Overlay;
// Text content stays bilingual regardless of the interface locale.
pub const SAMPLE: (&str, &str) = ("Buenos días a todos.", "Good morning, everyone.");

struct Row {
    key: u64,
    profile: String,
    text: String,
    translation: Option<String>,
    since: Instant,
    pending: bool,
}
impl Row {
    fn remaining(&self, cfg: &Config) -> Duration {
        let duration = if !self.visible(cfg) {
            Duration::from_millis(cfg.translation_budget_ms())
        } else {
            cfg.reading_time(&self.text, self.translation.as_deref())
        };
        duration.saturating_sub(self.since.elapsed())
    }
    fn visible(&self, cfg: &Config) -> bool {
        cfg.mode != "translation" || !self.pending
    }
}
#[derive(Default)]
pub struct Display {
    overlay: Option<Overlay>,
    rows: VecDeque<Row>,
    early: Option<(u64, String)>,
}
impl Display {
    pub fn new(cfg: &Config) -> Result<Self> {
        Ok(Self {
            overlay: Some(cfg.overlay()?),
            rows: VecDeque::new(),
            early: None,
        })
    }
    pub fn apply(&mut self, cfg: &Config, changed_backend: bool) -> Result<()> {
        if changed_backend || self.overlay.is_none() {
            let next = cfg.overlay()?;
            self.overlay = Some(next);
        } else if let Some(overlay) = &self.overlay {
            overlay.set_target(if cfg.monitor == "all" {
                subtitle_overlay::OutputTarget::All
            } else {
                subtitle_overlay::OutputTarget::Name(cfg.monitor.clone())
            })?;
            overlay.set_style(cfg.style()?)?;
        }
        self.paint(cfg)
    }
    #[cfg(feature = "desktop")]
    pub fn latest(&self, cfg: &Config) -> Option<(String, Option<String>, String)> {
        self.rows
            .iter()
            .rev()
            .find(|r| r.visible(cfg) && !r.remaining(cfg).is_zero())
            .map(|row| {
                (
                    self.labeled(cfg, row.key, &row.text),
                    row.translation
                        .as_deref()
                        .map(|text| self.labeled(cfg, row.key, text)),
                    row.profile.clone(),
                )
            })
    }
    pub fn remaining(&self, cfg: &Config) -> Duration {
        self.rows
            .iter()
            .filter(|r| r.visible(cfg))
            .map(|r| r.remaining(cfg))
            .max()
            .unwrap_or_default()
    }
    pub fn preview(&mut self, cfg: &Config) -> Result<()> {
        self.preview_profile(cfg, "")
    }
    pub fn preview_profile(&mut self, cfg: &Config, profile: &str) -> Result<()> {
        self.apply(cfg, true)?;
        self.rows.clear();
        self.rows.push_back(Row {
            key: 0,
            profile: profile.to_owned(),
            pending: false,
            text: SAMPLE.0.into(),
            translation: Some(SAMPLE.1.into()),
            since: Instant::now(),
        });
        self.paint(cfg)
    }
    pub fn update(&mut self, cfg: &Config, event: &Event) -> Result<()> {
        match event {
            Event::Original(key, text, done, route) => {
                let both = cfg.input.source == "both";
                if both {
                    if let Some(old) = self
                        .rows
                        .iter()
                        .find(|r| r.key % 2 == key % 2 && r.key != *key)
                    {
                        if let Some(overlay) = &self.overlay {
                            overlay.remove(&old.key.to_string())?;
                        }
                    }
                }
                self.rows.retain(|row| {
                    if both {
                        row.key % 2 != key % 2
                    } else {
                        row.key != *key
                    }
                });
                let profile = if self.early.as_ref().is_some_and(|(id, _)| id == key) {
                    self.early.take().unwrap().1
                } else {
                    cfg.origin(*key).to_owned()
                };
                self.rows.push_back(Row {
                    key: *key,
                    profile,
                    pending: !done || route.is_some(),
                    text: text.clone(),
                    translation: None,
                    since: Instant::now(),
                });
                if self.rows.len() > 2 {
                    let old = self.rows.pop_front().unwrap();
                    if let Some(overlay) = &self.overlay {
                        overlay.remove(&old.key.to_string())?;
                    }
                }
            }
            Event::Speaker(key, label) => {
                let profile = format!("speaker:{label}");
                if let Some(row) = self.rows.iter_mut().find(|r| r.key == *key) {
                    row.profile = profile.clone();
                }
                // A partial can still be visible when the embedding beats final ASR.
                self.early = Some((*key, profile));
            }
            Event::Translated(key, _) | Event::Fallback(key) => {
                if let Some(row) = self
                    .rows
                    .iter_mut()
                    .find(|r| r.key == *key && !r.remaining(cfg).is_zero())
                {
                    // In translation-only mode the viewer has seen no text yet.
                    if cfg.dynamic_duration && !row.visible(cfg) {
                        row.since = Instant::now();
                    }
                    if let Event::Translated(_, text) = event {
                        row.translation = Some(text.clone());
                    }
                    row.pending = false;
                }
            }
            _ => return Ok(()),
        }
        self.paint(cfg)
    }
    pub fn profile(&self, key: u64) -> Option<&str> {
        self.rows
            .iter()
            .find(|row| row.key == key)
            .map(|row| row.profile.as_str())
    }
    pub fn labeled(&self, cfg: &Config, key: u64, text: &str) -> String {
        cfg.voice_style(self.profile(key).unwrap_or_else(|| cfg.origin(key)))
            .prefix(text)
    }
    fn paint(&mut self, cfg: &Config) -> Result<()> {
        if let Some(overlay) = &self.overlay {
            for old in self.rows.iter().filter(|r| r.remaining(cfg).is_zero()) {
                overlay.remove(&old.key.to_string())?;
            }
        }
        self.rows.retain(|r| !r.remaining(cfg).is_zero());
        if let Some(overlay) = &self.overlay {
            for row in &self.rows {
                if !row.visible(cfg) {
                    overlay.remove(&row.key.to_string())?;
                    continue;
                }
                let ttl = row.remaining(cfg);
                if !ttl.is_zero() {
                    overlay.upsert(
                        cfg.voice_caption(
                            &row.profile,
                            &row.key.to_string(),
                            &self.labeled(cfg, row.key, &row.text),
                            row.translation
                                .as_deref()
                                .map(|text| self.labeled(cfg, row.key, text))
                                .as_deref(),
                            ttl,
                        )?,
                    )?;
                }
            }
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dual_labels_follow_finals_and_late_updates() -> Result<()> {
        let mut d = Display::default();
        let mut cfg = Config::default();
        cfg.input.source = "both".into();
        d.update(&cfg, &Event::Original(1, "one".into(), true, None))?;
        d.update(&cfg, &Event::Original(2, "two".into(), false, None))?;
        d.update(&cfg, &Event::Speaker(2, "Ana".into()))?;
        d.update(&cfg, &Event::Original(2, "two".into(), true, Some("en-es")))?;
        assert_eq!(d.labeled(&cfg, 1, "one"), "You: one");
        assert_eq!(d.labeled(&cfg, 2, "two"), "Ana: two");
        d.update(&cfg, &Event::Original(4, "four".into(), true, None))?;
        d.update(&cfg, &Event::Translated(2, "dos".into()))?;
        assert_eq!(d.rows.len(), 2);
        assert_eq!(d.labeled(&cfg, 4, "four"), "Remote: four");
        d.update(&cfg, &Event::Speaker(4, "Bob".into()))?;
        assert_eq!(d.labeled(&cfg, 4, "four"), "Bob: four");
        assert_eq!(d.labeled(&cfg, 1, "one"), "You: one");
        Ok(())
    }

    #[test]
    fn translation_only_does_not_flash_source() -> Result<()> {
        let mut d = Display::default();
        let mut cfg = Config {
            mode: "translation".into(),
            ..Config::default()
        };
        d.update(&cfg, &Event::Original(1, "hola".into(), false, None))?;
        assert!(!d.rows[0].visible(&cfg));
        d.update(
            &cfg,
            &Event::Original(1, "hola".into(), true, Some("es-en")),
        )?;
        assert!(!d.rows[0].visible(&cfg));
        cfg.mode = "bilingual".into();
        assert!(d.rows[0].visible(&cfg));
        cfg.mode = "translation".into();
        d.update(&cfg, &Event::Fallback(1))?;
        assert!(d.rows[0].visible(&cfg));
        d.update(&cfg, &Event::Original(2, "bonjour".into(), true, None))?;
        assert!(d.rows[1].visible(&cfg));
        Ok(())
    }
    #[test]
    fn dynamic_translation_timing() -> Result<()> {
        let mut d = Display::default();
        let mut cfg = Config {
            dynamic_duration: true,
            mode: "translation".into(),
            ..Config::default()
        };
        d.update(
            &cfg,
            &Event::Original(1, "hola".into(), true, Some("es-en")),
        )?;
        d.rows[0].since -= Duration::from_secs(3);
        assert!(d.remaining(&cfg).is_zero());
        d.update(&cfg, &Event::Translated(1, "a".repeat(60)))?;
        assert!(d.remaining(&cfg) > Duration::from_secs(3));
        cfg.mode = "bilingual".into();
        d.rows[0].since -= Duration::from_secs(5);
        d.update(&cfg, &Event::Translated(1, "b".repeat(120)))?;
        assert!(d.rows.is_empty());
        Ok(())
    }
    #[test]
    fn stale_reply() -> Result<()> {
        let mut d = Display::default();
        let cfg = Config::default();
        for id in 1..=3 {
            d.update(&cfg, &Event::Original(id, "hola".into(), true, None))?;
        }
        d.update(&cfg, &Event::Translated(1, "late".into()))?;
        assert_eq!(d.rows.len(), 2);
        assert!(d.rows.iter().all(|r| r.translation.is_none()));
        d.rows[0].since -= Duration::from_secs(10);
        d.update(&cfg, &Event::Translated(2, "expired".into()))?;
        assert_eq!(d.rows.len(), 1);
        Ok(())
    }
}
