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
            let path = if rel == RUNTIME {
                crate::config::data().join(rel)
            } else {
                cfg.models.join(rel)
            };
            let report = |bytes| (done + bytes) as f64 / total as f64;
            progress(speech, report(0), rel);
            if rel == GGUF && hash == "PENDING" {
                check_local_gguf(&path)?;
            } else if !verified(&path, size, hash)? {
                ensure!(
                    download,
                    "{} · {}",
                    tr(
                        "Missing file or SHA-256 mismatch",
                        "Falta el archivo o no coincide su SHA-256"
                    ),
                    path.display()
                );
                let mut install = |reader: &mut dyn Read| {
                    install_verified(&path, reader, size, hash, |count| {
                        progress(speech, report(count), rel)
                    })
                };
                if rel == RUNTIME {
                    provision_runtime(url, install)?;
                } else {
                    let mut reader = download_file(url, rel)?;
                    install(&mut reader)?;
                }
            }
            done += size;
        }
        if !speech && !cfg.translation.hymt() {
            for route in ["es-en", "en-es"] {
                graph::export(&cfg.models.join("hf").join(format!("{}-{route}", cfg.model)))?;
            }
        }
        progress(speech, 1., tr("Verified", "Verificado"));
    }
    Ok(())
}

pub const CPU: &str = "llama/b7400-cpu.tar.gz";
pub const VULKAN: &str = "llama/b7400-vulkan.tar.gz";
pub const GGUF: &str = "hymt/HY-Q2_K-imat.gguf";

// Draft only. Never trust an unpinned download. Remove this local override
// when the publisher provides the final size and digest in models.tsv.
fn check_local_gguf(path: &Path) -> Result<()> {
    let hash = std::env::var("HYMT_GGUF_SHA256").context(tr(
        "HY-MT publication pending. Set HYMT_GGUF_SHA256 for a local model (docs/MODELS.md).",
        "HY-MT pendiente de publicación. Define HYMT_GGUF_SHA256 para un modelo local (docs/MODELS.md)."
    ))?;
    let size = path
        .metadata()
        .with_context(|| path.display().to_string())?
        .len();
    ensure!(
        size > 0 && verified(path, size, &hash)?,
        tr("Invalid local GGUF", "GGUF local no válido")
    );
    Ok(())
}

// Verify the exact bytes we unpack. Keep executables and their shared libraries
// together in a private, per-process directory for the lifetime of the child.
pub fn llama_binary(root: &Path, gpu: bool) -> Result<tempfile::TempDir> {
    let (name, size, digest, _) = artifacts(if gpu { VULKAN } else { CPU }).next().unwrap();
    let mut bytes = Vec::new();
    fs::File::open(root.join(name))?
        .take(size + 1)
        .read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() as u64 == size && format!("{:x}", Sha256::digest(&bytes)) == digest,
        tr(
            "Invalid llama.cpp archive",
            "Archivo de llama.cpp no válido"
        )
    );
    let dir = tempfile::tempdir_in(root)?;
    tar::Archive::new(flate2::read::GzDecoder::new(&bytes[..])).unpack(dir.path())?;
    Ok(dir)
}

pub const RUNTIME: &str = "libonnxruntime.so";
const MEMBER: &str = "onnxruntime-linux-x64-1.32.0/lib/libonnxruntime.so.1.32.0";

fn runtime_artifact() -> Artifact {
    artifacts(RUNTIME)
        .next()
        .expect("embedded runtime manifest entry")
}

pub fn bundled_runtime() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    Some(exe.parent()?.parent()?.join("lib").join(RUNTIME))
}

pub fn valid_runtime(path: &Path) -> bool {
    let (_, size, hash, _) = runtime_artifact();
    verified(path, size, hash).unwrap_or(false)
}

fn download_file(url: &str, rel: &str) -> Result<impl Read> {
    Ok(ureq::get(url)
        .call()
        .with_context(|| format!("{} {rel}", tr("Could not download", "No se pudo descargar")))?
        .into_body()
        .into_reader())
}

fn provision_runtime(url: &str, install: impl FnOnce(&mut dyn Read) -> Result<()>) -> Result<()> {
    if let Some(path) = bundled_runtime().filter(|p| valid_runtime(p)) {
        return install(&mut fs::File::open(path)?);
    }
    ensure!(
        cfg!(all(
            target_os = "linux",
            target_arch = "x86_64",
            target_env = "gnu"
        )),
        "Automatic ONNX Runtime installation requires Linux x86-64 glibc"
    );
    let archive = download_file(url, RUNTIME)?;
    extract_runtime(archive, install)
}

fn extract_runtime(
    archive: impl Read,
    install: impl FnOnce(&mut dyn Read) -> Result<()>,
) -> Result<()> {
    let decoded = flate2::read::GzDecoder::new(archive);
    let mut tar = tar::Archive::new(decoded.take(128 * 1024 * 1024));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.header().entry_type().is_file() && entry.path()?.as_ref() == Path::new(MEMBER) {
            return install(&mut entry);
        }
    }
    anyhow::bail!("Missing {MEMBER} in ONNX Runtime archive")
}

fn install_verified(
    path: &Path,
    reader: &mut dyn Read,
    size: u64,
    hash: &str,
    mut progress: impl FnMut(u64),
) -> Result<()> {
    let folder = path.parent().context("Missing artifact directory")?;
    fs::create_dir_all(folder)?;
    let mut temp = tempfile::NamedTempFile::new_in(folder)?;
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
        progress(count);
    }
    ensure!(
        size == count && format!("{:x}", digest.finalize()) == hash,
        "{} · {}",
        tr("Checksum mismatch", "La suma de verificación no coincide"),
        path.display()
    );
    temp.persist(path)?;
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
        let mut files = vec![runtime_artifact()];
        files.extend(artifacts("onnx/fluid/"));
        if cfg.diarize() {
            files.extend(artifacts(crate::speaker::MODEL));
        }
        if let Some(path) = denoiser(cfg) {
            files.extend(artifacts(path));
        }
        files
    } else if cfg.mode == "original" {
        Vec::new()
    } else if cfg.translation.hymt() {
        use crate::config::Gpu;
        let mut files = Vec::new();
        if cfg.translation.gpu != Gpu::Enabled(true) {
            files.extend(artifacts(CPU));
        }
        if cfg.translation.gpu != Gpu::Enabled(false) {
            files.extend(artifacts(VULKAN));
        }
        if cfg.translation.bilingual() {
            files.extend(artifacts("lid/"));
        }
        files.extend(artifacts(GGUF));
        files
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
        for &(name, size, hash, _) in &files {
            let path = if name == RUNTIME {
                crate::config::data().join(name)
            } else {
                cfg.models.join(name)
            };
            if path.metadata().is_ok_and(|m| {
                m.is_file()
                    && (m.len() == size || (name == GGUF && hash == "PENDING" && m.len() > 0))
            }) {
                present += 1;
            } else {
                missing_bytes += if name == RUNTIME { 13_425_244 } else { size };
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
        if name == RUNTIME {
            continue;
        }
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
        if name == GGUF && digest == "PENDING" {
            return check_local_gguf(&root.join(name));
        }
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
    #[ignore = "requires both prepared b7400 archives under SUBTITLE_MODELS"]
    fn official_llama_binaries() -> Result<()> {
        let root = Config::default().models;
        for gpu in [false, true] {
            let dir = llama_binary(&root, gpu)?;
            let bin = dir.path().join("llama-b7400");
            assert!(std::process::Command::new(bin.join("llama-server"))
                .env("LD_LIBRARY_PATH", &bin)
                .arg("--version")
                .status()?
                .success());
        }
        Ok(())
    }

    #[test]
    fn translation_artifacts_follow_profile() -> Result<()> {
        let mut cfg = Config::parse("[translation]\nengine='hymt'")?;
        let files = |cfg: &Config| {
            selected(cfg, false)
                .into_iter()
                .map(|row| row.0)
                .collect::<Vec<_>>()
        };
        assert_eq!(files(&cfg), [CPU, VULKAN, "lid/lid.176.ftz", GGUF]);
        cfg.translation.target_lang = "fr".into();
        cfg.translation.gpu = crate::config::Gpu::Enabled(false);
        assert_eq!(files(&cfg), [CPU, GGUF]);
        cfg.translation.gpu = crate::config::Gpu::Enabled(true);
        assert_eq!(files(&cfg), [VULKAN, GGUF]);
        cfg.mode = "original".into();
        assert!(files(&cfg).is_empty());
        Ok(())
    }

    #[test]
    fn denoiser_download_is_opt_in() -> Result<()> {
        let mut cfg = Config::parse("")?;
        assert_eq!(cfg.noise_reduction, "rnnoise");
        let base = selected(&cfg, true);
        assert_eq!(base[0].0, RUNTIME);
        assert!(base[1..]
            .iter()
            .all(|file| file.0.starts_with("onnx/fluid/")));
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
        assert!(speech.0 <= 1);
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
    fn runtime_archive_verifies_member_before_replacement() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let destination = dir.path().join(RUNTIME);
        fs::write(&destination, b"prior")?;
        let encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        let mut archive = tar::Builder::new(encoder);
        for (path, bytes) in [("ignore", b"other"), (MEMBER, b"valid")] {
            let mut header = tar::Header::new_gnu();
            header.set_size(bytes.len() as u64);
            header.set_cksum();
            archive.append_data(&mut header, path, &bytes[..])?;
        }
        let bytes = archive.into_inner()?.finish()?;
        let install = |digest: &str| {
            extract_runtime(&bytes[..], |reader| {
                install_verified(&destination, reader, 5, digest, |_| {})
            })
        };
        assert!(install("wrong").is_err());
        assert_eq!(fs::read(&destination)?, b"prior");
        assert_eq!(fs::read_dir(dir.path())?.count(), 1);
        install(&format!("{:x}", Sha256::digest(b"valid")))?;
        assert_eq!(fs::read(&destination)?, b"valid");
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
