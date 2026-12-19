use crate::{config::Config, i18n::tr};
use anyhow::{ensure, Result};
use std::{fs, path::PathBuf};

/// Keep the last accepted profile separate from a rejected external edit.
/// A failed reload must not silently authorize overwriting that file.
pub struct Profile {
    pub path: PathBuf,
    accepted: Option<String>,
    rejected: Option<String>,
}

impl Profile {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            accepted: None,
            rejected: None,
        }
    }
    fn disk(&self) -> Result<Option<String>> {
        match fs::read_to_string(&self.path) {
            Ok(raw) => Ok(Some(raw)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e.into()),
        }
    }
    pub fn changed(&mut self, force: bool) -> Result<Option<(Config, Option<String>)>> {
        let raw = self.disk()?;
        if !force && (raw == self.accepted || (raw.is_some() && raw == self.rejected)) {
            if raw == self.accepted {
                self.rejected = None;
            }
            return Ok(None);
        }
        let cfg = match &raw {
            Some(text) => match Config::parse(text) {
                Ok(cfg) => cfg,
                Err(err) => {
                    self.rejected = raw;
                    return Err(err);
                }
            },
            // An editor may briefly unlink the file while saving.
            None if !force => return Ok(None),
            None => Config::default(),
        };
        Ok(Some((cfg, raw)))
    }
    pub fn accept(&mut self, raw: Option<String>) {
        self.accepted = raw;
        self.rejected = None;
    }
    pub fn save(&mut self, cfg: &Config) -> Result<()> {
        ensure!(
            self.disk()? == self.accepted,
            tr(
                "Profile changed on disk. Check the file and revert before saving.",
                "El perfil cambió en disco. Revisa el archivo y pulsa Revertir antes de guardar."
            )
        );
        cfg.save(&self.path)?;
        self.accept(Some(toml::to_string_pretty(cfg)?));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejected_edit_is_not_replaced_by_save() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut profile = Profile::new(dir.path().join("profile.toml"));
        let cfg = Config::default();
        profile.save(&cfg)?;
        assert!(profile.changed(false)?.is_none());
        fs::write(&profile.path, "language='?'")?;
        assert!(profile.changed(false).is_err());
        assert!(profile.changed(false)?.is_none());
        assert!(profile.save(&cfg).is_err());
        assert_eq!(fs::read_to_string(&profile.path)?, "language='?'");
        fs::write(&profile.path, "language='es'")?;
        let (next, raw) = profile.changed(false)?.unwrap();
        assert!(profile.save(&cfg).is_err());
        profile.accept(raw);
        profile.save(&next)?;
        assert_eq!(Config::load(&profile.path)?, next);
        Ok(())
    }
}
