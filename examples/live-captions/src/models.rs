use crate::{config::Config, graph, i18n::tr};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    os::unix::fs::MetadataExt,
    path::Path,
};

// Only for deciding whether an already loaded engine can be reused. Never
// authorize loading a new model on the basis of metadata alone.
#[derive(Debug, PartialEq, Eq)]
pub struct Revision(Vec<(u64, u64, u64, i64, i64)>);

impl Revision {
    pub fn of(root: &Path, prefix: &str) -> Option<Self> {
        Self::new(
            root,
            artifacts(prefix).map(|(name, size, _, _)| (name, size)),
        )
    }
    pub fn new(root: &Path, files: impl IntoIterator<Item = (&'static str, u64)>) -> Option<Self> {
        let files: Option<Vec<_>> = files
            .into_iter()
            .map(|(name, size)| {
                let m = root.join(name).metadata().ok()?;
                (m.is_file() && m.len() == size)
                    .then(|| (m.dev(), m.ino(), m.len(), m.ctime(), m.ctime_nsec()))
            })
            .collect();
        files.filter(|v| !v.is_empty()).map(Self)
    }
}

/// Check the pinned artifacts before publishing a download. Keep any working
/// file until its replacement has been verified in the same directory.
pub fn prepare(
    cfg: &Config,
    download: bool,
    mut progress: impl FnMut(bool, f64, &str),
) -> Result<()> {
    cfg.validate()?;
    for speech in [true, false] {
        if !speech && cfg.mode == "original" {
            continue;
        }
        let files = selected(cfg, speech);
        ensure!(
            !files.is_empty(),
            tr("Model manifest missing", "Falta el manifiesto de modelos")
        );
        let total = files.iter().map(|r| r.1).sum::<u64>();
        let mut done = 0;
        for (rel, size, hash, url) in files {
            let path = cfg.models.join(rel);
            let report = |bytes| (done + bytes) as f64 / total as f64;
            progress(speech, report(0), rel);
            if !verified(&path, size, hash)? {
                ensure!(
                    download,
                    "{} · {}",
                    tr(
                        "Missing file or SHA-256 mismatch",
                        "Falta el archivo o no coincide su SHA-256"
                    ),
                    path.display()
                );
                let folder = path
                    .parent()
                    .context(tr("Missing model directory", "Falta la carpeta de modelos"))?;
                fs::create_dir_all(folder)?;
                let mut temp = tempfile::NamedTempFile::new_in(folder)?;
                let mut reader = ureq::get(url)
                    .call()
                    .with_context(|| {
                        format!("{} {rel}", tr("Could not download", "No se pudo descargar"))
                    })?
                    .into_body()
                    .into_reader();
                let mut buf = vec![0; 256 * 1024];
                let mut count = 0;
                let mut digest = Sha256::new();
                loop {
                    let n = reader.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    count += n as u64;
                    ensure!(
                        count <= size,
                        tr("File too large", "Archivo demasiado grande")
                    );
                    digest.update(&buf[..n]);
                    temp.write_all(&buf[..n])?;
                    progress(speech, report(count), rel);
                }
                ensure!(
                    size == count && format!("{:x}", digest.finalize()) == hash,
                    "{} · {rel}",
                    tr("Checksum mismatch", "La suma de verificación no coincide")
                );
                temp.persist(path)?;
            }
            done += size;
        }
        if !speech {
            for route in ["es-en", "en-es"] {
                graph::export(&cfg.models.join("hf").join(format!("{}-{route}", cfg.model)))?;
            }
        }
        progress(speech, 1., tr("Verified", "Verificado"));
    }
    Ok(())
}
pub fn verified(path: &Path, size: u64, expected: &str) -> Result<bool> {
    if !path.is_file() || path.metadata()?.len() != size {
        return Ok(false);
    }
    let mut hash = Sha256::new();
    let mut reader = fs::File::open(path)?;
    let mut buf = vec![0; 256 * 1024];
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(format!("{:x}", hash.finalize()) == expected)
}

type Artifact = (&'static str, u64, &'static str, &'static str);
pub fn denoiser(cfg: &Config) -> Option<&'static str> {
    match cfg.noise_reduction.as_str() {
        "nano" => Some("onnx/denoise/nano.onnx"),
        "large" => Some("onnx/denoise/large.onnx"),
        _ => None,
    }
}
fn selected(cfg: &Config, speech: bool) -> Vec<Artifact> {
    if speech {
        let mut files: Vec<_> = artifacts("onnx/fluid/").collect();
        if cfg.diarize() {
            files.extend(artifacts(crate::speaker::MODEL));
        }
        if let Some(path) = denoiser(cfg) {
            files.extend(artifacts(path));
        }
        files
    } else if cfg.mode == "original" {
        Vec::new()
    } else {
        artifacts(&format!("hf/{}-", cfg.model))
            .chain(artifacts("lid/"))
            .collect()
    }
}

#[cfg(feature = "desktop")]
pub fn inventory(cfg: &Config) -> [(usize, usize, u64); 2] {
    // A quick estimate for setup. Preparation still checks every digest.
    [true, false].map(|speech| {
        let files = selected(cfg, speech);
        let mut present = 0;
        let mut missing_bytes = 0;
        for &(name, size, _, _) in &files {
            if cfg
                .models
                .join(name)
                .metadata()
                .is_ok_and(|m| m.is_file() && m.len() == size)
            {
                present += 1;
            } else {
                missing_bytes += size;
            }
        }
        (present, files.len(), missing_bytes)
    })
}

fn artifacts(prefix: &str) -> impl Iterator<Item = Artifact> + '_ {
    include_str!("../models.tsv")
        .lines()
        .filter(move |s| s.starts_with(prefix))
        .map(|row| {
            let mut fields = row.split('\t');
            (
                fields.next().unwrap(),
                fields.next().unwrap().parse::<u64>().unwrap(),
                fields.next().unwrap(),
                fields.next().unwrap(),
            )
        })
}
#[cfg(feature = "desktop")]
pub fn available(cfg: &Config) -> Result<()> {
    for (name, size, _, _) in selected(cfg, true) {
        ensure!(
            cfg.models
                .join(name)
                .metadata()
                .is_ok_and(|m| m.len() == size),
            tr(
                "Speech model missing. Check the selected folder.",
                "No se encontró el modelo de voz. Revisa la carpeta seleccionada."
            )
        );
    }
    Ok(())
}

pub fn check(root: &Path, prefix: &str) -> Result<()> {
    let mut count = 0;
    for (name, size, digest, _) in artifacts(prefix) {
        ensure!(
            verified(&root.join(name), size, digest)?,
            "{name} · {}",
            tr(
                "File missing or damaged. Prepare the models again.",
                "Falta el archivo o está dañado. Vuelve a preparar los modelos."
            )
        );
        count += 1;
    }
    ensure!(count > 0, tr("Unknown model", "Modelo desconocido"));
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denoiser_download_is_opt_in() -> Result<()> {
        let mut cfg = Config::parse("")?;
        assert_eq!(cfg.noise_reduction, "rnnoise");
        let base = selected(&cfg, true);
        assert!(base.iter().all(|file| file.0.starts_with("onnx/fluid/")));
        cfg.noise_reduction = "off".into();
        assert_eq!(selected(&cfg, true), base);
        cfg.noise_reduction = "large".into();
        let large = selected(&cfg, true);
        assert_eq!(large.len(), base.len() + 1);
        assert_eq!(large.last().unwrap().0, "onnx/denoise/large.onnx");
        cfg.noise_reduction = "nano".into();
        let nano = selected(&cfg, true);
        assert_eq!(nano.len(), base.len() + 1);
        assert_eq!(nano.last().unwrap().0, "onnx/denoise/nano.onnx");
        cfg.noise_reduction = "unknown".into();
        assert!(cfg.validate().is_err());
        Ok(())
    }

    #[cfg(feature = "desktop")]
    #[test]
    fn inventory_tracks_missing_files_and_mode() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let mut cfg = Config {
            models: dir.path().to_owned(),
            ..Config::default()
        };
        let [speech, translation] = inventory(&cfg);
        assert_eq!(speech.0, 0);
        assert!(speech.1 > 0 && speech.2 > 0);
        assert_eq!(translation.0, 0);
        assert!(translation.1 > 0 && translation.2 > 0);
        let (name, size, _, _) = artifacts("lid/").next().unwrap();
        fs::create_dir(dir.path().join("lid"))?;
        let file = fs::File::create(dir.path().join(name))?;
        file.set_len(size - 1)?;
        assert_eq!(inventory(&cfg), [speech, translation]);
        file.set_len(size)?;
        assert_eq!(
            inventory(&cfg),
            [speech, (1, translation.1, translation.2 - size)]
        );
        cfg.mode = "original".into();
        assert_eq!(inventory(&cfg), [speech, (0, 0, 0)]);
        Ok(())
    }

    #[test]
    fn corrupt() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("example");
        fs::write(&path, b"abc")?;
        let digest = format!("{:x}", Sha256::digest(b"abc"));
        assert!(verified(&path, 3, &digest)?);
        fs::write(&path, b"xyz")?;
        assert!(!verified(&path, 3, &digest)?);
        assert!(check(dir.path(), "hf/tiny-es-en/").is_err());
        Ok(())
    }
}
