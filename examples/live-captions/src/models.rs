use crate::{config::Config, graph};
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
};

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
        ensure!(!files.is_empty(), "manifest missing");
        let total = files.iter().map(|r| r.1).sum::<u64>();
        let mut done = 0;
        for (rel, size, hash, url) in files {
            let path = cfg.models.join(rel);
            let report = |bytes| (done + bytes) as f64 / total as f64;
            progress(speech, report(0), rel);
            if !verified(&path, size, hash)? {
                ensure!(
                    download,
                    "Falta el archivo o no coincide su SHA-256: {}",
                    path.display()
                );
                let folder = path.parent().context("model directory")?;
                fs::create_dir_all(folder)?;
                let mut temp = tempfile::NamedTempFile::new_in(folder)?;
                let mut reader = ureq::get(url).call()?.into_body().into_reader();
                let mut buf = vec![0; 256 * 1024];
                let mut count = 0;
                let mut digest = Sha256::new();
                loop {
                    let n = reader.read(&mut buf)?;
                    if n == 0 {
                        break;
                    }
                    count += n as u64;
                    ensure!(count <= size, "archivo demasiado grande");
                    digest.update(&buf[..n]);
                    temp.write_all(&buf[..n])?;
                    progress(speech, report(count), rel);
                }
                ensure!(
                    size == count && format!("{:x}", digest.finalize()) == hash,
                    "checksum incorrecto {rel}"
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
        progress(speech, 1., "Verificado");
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
fn selected(cfg: &Config, speech: bool) -> Vec<Artifact> {
    if speech {
        artifacts("onnx/fluid/").collect()
    } else if cfg.mode == "original" {
        Vec::new()
    } else {
        artifacts(&format!("hf/{}-", cfg.model))
            .chain(artifacts("lid/"))
            .collect()
    }
}

#[cfg(feature = "desktop")]
pub fn pending_bytes(cfg: &Config) -> u64 {
    // A quick estimate for setup. Preparation still checks every digest.
    [true, false]
        .into_iter()
        .flat_map(|speech| selected(cfg, speech))
        .filter(|(name, size, _, _)| {
            !cfg.models
                .join(name)
                .metadata()
                .is_ok_and(|m| m.len() == *size)
        })
        .map(|(_, size, _, _)| size)
        .sum()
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
pub fn available(root: &Path) -> Result<()> {
    for (name, size, _, _) in artifacts("onnx/fluid/") {
        ensure!(
            root.join(name).metadata().is_ok_and(|m| m.len() == size),
            "No se encontró el modelo de voz. Revisa la carpeta antes de cambiarla."
        );
    }
    Ok(())
}

pub fn check(root: &Path, prefix: &str) -> Result<()> {
    let mut count = 0;
    for (name, size, digest, _) in artifacts(prefix) {
        ensure!(
            verified(&root.join(name), size, digest)?,
            "Falta o está dañado {name}. Usa Preparar modelos."
        );
        count += 1;
    }
    ensure!(count > 0, "Modelo desconocido");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
