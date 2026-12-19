use crate::{config::Config, engine::Event};
use anyhow::Result;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};
use subtitle_overlay::Overlay;
struct Row {
    key: u64,
    text: String,
    translation: Option<String>,
    since: Instant,
}
#[derive(Default)]
pub struct Display {
    overlay: Option<Overlay>,
    rows: VecDeque<Row>,
}
impl Display {
    pub fn new(cfg: &Config) -> Result<Self> {
        Ok(Self {
            overlay: Some(cfg.overlay()?),
            rows: VecDeque::new(),
        })
    }
    pub fn apply(&mut self, cfg: &Config, changed_backend: bool) -> Result<()> {
        if changed_backend || self.overlay.is_none() {
            let next = cfg.overlay()?;
            self.overlay = Some(next);
        } else if let Some(overlay) = &self.overlay {
            overlay.set_style(cfg.style()?)?;
            overlay.set_target(if cfg.monitor == "all" {
                subtitle_overlay::OutputTarget::All
            } else {
                subtitle_overlay::OutputTarget::Name(cfg.monitor.clone())
            })?;
        }
        self.paint(cfg)
    }
    #[cfg(feature = "desktop")]
    pub fn latest(&self, cfg: &Config) -> Option<(&str, Option<&str>)> {
        self.rows
            .back()
            .filter(|r| r.since.elapsed() < Duration::from_millis(cfg.ttl_ms))
            .map(|row| (row.text.as_str(), row.translation.as_deref()))
    }
    pub fn preview(&mut self, cfg: &Config) -> Result<()> {
        self.apply(cfg, true)?;
        self.rows.clear();
        self.rows.push_back(Row {
            key: 0,
            text: "Buenos días a todos.".into(),
            translation: Some("Good morning, everyone.".into()),
            since: Instant::now(),
        });
        self.paint(cfg)
    }
    pub fn update(&mut self, cfg: &Config, event: &Event) -> Result<()> {
        match event {
            Event::Original(key, text, _, _) => {
                self.rows.retain(|row| row.key != *key);
                self.rows.push_back(Row {
                    key: *key,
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
            Event::Translated(key, text) => {
                if let Some(row) = self.rows.iter_mut().find(|r| r.key == *key) {
                    row.translation = Some(text.clone());
                }
            }
            _ => return Ok(()),
        }
        self.paint(cfg)
    }
    fn paint(&mut self, cfg: &Config) -> Result<()> {
        let duration = Duration::from_millis(cfg.ttl_ms);
        if let Some(overlay) = &self.overlay {
            for old in self.rows.iter().filter(|r| r.since.elapsed() >= duration) {
                overlay.remove(&old.key.to_string())?;
            }
        }
        self.rows.retain(|r| r.since.elapsed() < duration);
        if let Some(overlay) = &self.overlay {
            for row in &self.rows {
                let ttl = duration.saturating_sub(row.since.elapsed());
                if !ttl.is_zero() {
                    overlay.upsert(cfg.caption(
                        &row.key.to_string(),
                        &row.text,
                        row.translation.as_deref(),
                        ttl,
                    )?)?;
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
