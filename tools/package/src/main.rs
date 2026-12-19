//! Build a reproducible SDK from the release binaries and pinned Cargo inventory.
use anyhow::{ensure, Context, Result};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::Write,
    path::PathBuf,
    process::Command,
};
use zip::{write::SimpleFileOptions, ZipWriter};

fn output(bin: &str, args: &[&str]) -> Result<String> {
    let r = Command::new(bin).args(args).output()?;
    ensure!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    Ok(String::from_utf8(r.stdout)?)
}
fn main() -> Result<()> {
    let host = output("rustc", &["-vV"])?
        .lines()
        .find_map(|s| s.strip_prefix("host: "))
        .context("host triple")?
        .to_owned();
    ensure!(host.contains("linux"), "Linux required");
    let metadata: serde_json::Value = serde_json::from_str(&output(
        "cargo",
        &[
            "metadata",
            "--locked",
            "--format-version=1",
            "--filter-platform",
            &host,
        ],
    )?)?;
    let target = PathBuf::from(
        metadata["target_directory"]
            .as_str()
            .context("target dir")?,
    );
    let dist = target.join("dist");
    fs::create_dir_all(&dist)?;
    let temp = tempfile::tempdir_in(&dist)?;
    let mut files = BTreeMap::<String, PathBuf>::new();
    for name in [
        "LICENSE",
        "LICENSES.md",
        "README.md",
        "PLAN.md",
        "CONTRIBUTING.md",
        "include/subtitle_overlay.h",
        "examples/client.c",
        "examples/live-captions/README.md",
        "examples/live-captions/config.example.toml",
        "examples/live-captions/models.tsv",
        "examples/live-captions/captions.svg",
        "examples/live-captions/src/phrases.rs",
        "examples/live-captions/tests/short.tsv",
    ] {
        files.insert(name.into(), name.into());
    }
    for folder in ["docs", "integrations/gnome-shell"] {
        for path in fs::read_dir(folder)? {
            let p = path?.path();
            if p.is_file() {
                files.insert(p.display().to_string(), p);
            }
        }
    }
    for item in metadata["packages"].as_array().context("workspace")? {
        if item["source"].is_null() {
            continue;
        }
        let key = format!(
            "{}-{}",
            item["name"].as_str().unwrap(),
            item["version"].as_str().unwrap()
        );
        let dir = PathBuf::from(item["manifest_path"].as_str().unwrap());
        let mut found = false;
        for path in fs::read_dir(dir.parent().unwrap())? {
            let p = path?.path();
            let file = p.file_name().unwrap().to_string_lossy();
            if ["LICENSE", "LICENCE", "UNLICENSE", "COPYING", "NOTICE"]
                .iter()
                .any(|prefix| file.to_uppercase().starts_with(prefix))
            {
                if p.is_file() {
                    files.insert(format!("licenses/{key}/{file}"), p);
                    found = true;
                } else if p.is_dir() {
                    for entry in fs::read_dir(&p)? {
                        let entry = entry?;
                        if entry.path().is_file() {
                            files.insert(
                                format!(
                                    "licenses/{key}/{file}/{}",
                                    entry.file_name().to_string_lossy()
                                ),
                                entry.path(),
                            );
                            found = true;
                        }
                    }
                }
            }
        }
        if !found && key == "whatlang-0.18.0" {
            files.insert(
                format!("licenses/{key}/LICENSE"),
                PathBuf::from("tools/package/whatlang.LICENSE"),
            );
            found = true;
        }
        ensure!(found, "Check upstream notice before redistribution: {key}");
    }
    let release = target.join("release");
    for name in ["basic", "timed", "multi_monitor"] {
        files.insert(format!("bin/{name}"), release.join("examples").join(name));
    }
    files.insert("bin/live-captions".into(), release.join("live-captions"));
    files.insert(
        "lib/libsubtitle_overlay_ffi.so".into(),
        release.join("libsubtitle_overlay_ffi.so"),
    );
    let sdk = format!("subtitle-overlay-{host}.tar.gz");
    let ext = "subtitle-overlay@nglmercer.shell-extension.zip";
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(
        File::create(temp.path().join(&sdk))?,
        flate2::Compression::fast(),
    ));
    for (name, path) in files {
        let mut source =
            File::open(&path).with_context(|| format!("missing {}", path.display()))?;
        let mut header = tar::Header::new_gnu();
        header.set_size(source.metadata()?.len());
        header.set_mtime(0);
        header.set_mode(if name.starts_with("bin/") {
            0o755
        } else {
            0o644
        });
        header.set_cksum();
        tar.append_data(&mut header, format!("subtitle-overlay/{name}"), &mut source)?;
    }
    tar.into_inner()?.finish()?;
    let mut archive = ZipWriter::new(File::create(temp.path().join(ext))?);
    for name in ["LICENSE", "metadata.json", "extension.js"] {
        let file = if name == "LICENSE" {
            PathBuf::from(name)
        } else {
            PathBuf::from("integrations/gnome-shell").join(name)
        };
        archive.start_file(name, SimpleFileOptions::default())?;
        archive.write_all(&fs::read(file)?)?;
    }
    archive.finish()?;
    let mut sums = String::new();
    for name in [sdk.as_str(), ext] {
        let file = temp.path().join(name);
        sums.push_str(&format!("{:x}  {name}\n", Sha256::digest(fs::read(&file)?)));
        fs::rename(file, dist.join(name))?;
    }
    fs::write(dist.join("SHA256SUMS"), &sums)?;
    print!("{sums}");
    Ok(())
}
