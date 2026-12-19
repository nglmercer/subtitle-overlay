//! Opt-in short speech diagnostic. Avoids real audio devices and persistent files.
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

fn synthesize(root: &Path, wav: &Path) -> Result<Vec<String>> {
    let mut join = Command::new("sox");
    join.args(["-D", "-R"]);
    let source = root.join("source.wav");
    let mut expected = vec![];
    for row in include_str!("short.tsv").lines().skip(1) {
        let fields: [&str; 5] = row
            .split('\t')
            .collect::<Vec<_>>()
            .try_into()
            .map_err(|_| anyhow::anyhow!("Malformed fixture row {row}"))?;
        let [name, voice, _, route, text] = fields;
        let clip = root.join(name);
        ensure!(
            Command::new("espeak-ng")
                .args(["-v", voice, "-s", "145", "-a", "95", "-w"])
                .arg(&source)
                .arg(text)
                .status()?
                .success(),
            "Failed to synthesize {name}"
        );
        ensure!(
            Command::new("sox")
                .args(["-D", "-R"])
                .arg(&source)
                .args(["-b", "16"])
                .arg(&clip)
                .args(["rate", "16000", "pad", "0.25", "0.65"])
                .status()?
                .success(),
            "Failed to resample {name}"
        );
        join.arg(clip);
        expected.push(route.to_owned());
    }
    ensure!(
        join.arg(wav).status()?.success(),
        "Failed to assemble replay"
    );
    Ok(expected)
}

fn score(binary: &Path, wav: &Path, expected: &[String], device: &str) -> Result<()> {
    let profile = tempfile::tempdir()?;
    let output = Command::new(binary)
        .env("XDG_CONFIG_HOME", profile.path())
        .env("LANGUAGE", "en")
        .args([
            "--no-overlay",
            "--no-partials",
            "--metrics",
            "--mode",
            "translation",
            "--model",
            "tiny",
            "--speech-device",
            device,
            "--file",
        ])
        .arg(wav)
        .output()?;
    let log = String::from_utf8(output.stderr)?;
    let backend = match device {
        "vulkan" => "Fluid Vulkan ready",
        "cpu" => "Fluid CPU ready",
        _ => anyhow::bail!("Unknown backend {device}"),
    };
    ensure!(
        output.status.success()
            && log.contains(backend)
            && log.contains("Both directions ready")
            && !(device == "vulkan" && log.contains("Fluid CPU ready")),
        "{log}"
    );
    let mut routes = vec![];
    let mut delivered = BTreeSet::new();
    for line in String::from_utf8(output.stdout)?.lines() {
        let event: Value = serde_json::from_str(line)?;
        let id = || event["id"].as_u64().context("Missing caption ID");
        if event["final"] == true {
            ensure!(id()? == 1 + routes.len() as u64, "Finals out of order");
            routes.push(event["route"].as_str().unwrap_or("null").to_owned());
        } else if event["translated"] == true {
            ensure!(delivered.insert(id()?), "Duplicate translation");
        }
    }
    ensure!(
        routes.len() == expected.len(),
        "Cannot align {} finals to {} clips",
        routes.len(),
        expected.len()
    );
    let mut translated = 0;
    let mut held = 0;
    for (i, (actual, target)) in routes.iter().zip(expected).enumerate() {
        let id = i as u64 + 1;
        ensure!(
            delivered.remove(&id) == (actual != "null"),
            "Delivery failure for clip {id}"
        );
        if actual != target {
            println!("clip={id} expected={target} actual={actual}");
        } else if target == "null" {
            held += 1;
        } else {
            translated += 1;
        }
    }
    ensure!(delivered.is_empty(), "Unknown translation ID");
    let direct = log.matches("Dictionary").count();
    println!("{} {device} clips={} correct_routes={translated} correctly_held={held} dictionary={direct}",binary.display(),routes.len());
    Ok(())
}

#[test]
#[ignore = "requires espeak-ng, sox, Tiny, Fluid and ORT"]
fn short_utterances() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let wav = temp.path().join("replay.wav");
    let expected = synthesize(temp.path(), &wav)?;
    let current = Path::new(env!("CARGO_BIN_EXE_live-captions"));
    let devices = std::env::var("CAPTIONS_DEVICES").unwrap_or_else(|_| "cpu,vulkan".into());
    for device in devices.split(',') {
        if let Some(baseline) = std::env::var_os("CAPTIONS_BASELINE") {
            score(&PathBuf::from(baseline), &wav, &expected, device)?;
        }
        score(current, &wav, &expected, device)?;
    }
    Ok(())
}
