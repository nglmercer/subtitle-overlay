//! Opt-in, fresh-process comparison. Only routing IDs and timings enter the report.
use anyhow::{ensure, Context, Result};
use serde_json::Value;
use std::{
    io::{BufRead, BufReader},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::Instant,
};

fn run(binary: &Path, device: &str, wav: &Path, preset: &str) -> Result<[u128; 5]> {
    let home = tempfile::tempdir()?;
    let start = Instant::now();
    let mut child = Command::new(binary)
        .env("XDG_CONFIG_HOME", home.path())
        .env("LANGUAGE", "en")
        .args([
            "--speech-device",
            device,
            "--model",
            preset,
            "--mode",
            "translation",
            "--no-overlay",
            "--metrics",
            "--file",
        ])
        .arg(wav)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stderr = child.stderr.take().unwrap();
    let diagnostics = std::thread::spawn(move || {
        BufReader::new(stderr)
            .lines()
            .map_while(Result::ok)
            .collect::<Vec<_>>()
    });
    let mut speech = None;
    let mut translation = None;
    let mut first = None;
    let mut routes = vec![];
    let mut translated = vec![];
    let mut log = vec![];
    for line in BufReader::new(child.stdout.take().unwrap()).lines() {
        log.push((start.elapsed().as_millis(), line?));
    }
    let status = child.wait()?;
    let total = start.elapsed().as_millis();
    let diagnostics = diagnostics.join().unwrap();
    let backend = if device == "vulkan" {
        "Fluid Vulkan ready"
    } else {
        "Fluid CPU ready"
    };
    ensure!(
        status.success()
            && diagnostics.iter().any(|s| s.contains(backend))
            && diagnostics
                .iter()
                .any(|s| s.contains("Both directions ready"))
            && !diagnostics.iter().any(|s| s.contains("switching to CPU")
                || (device == "vulkan" && s.contains("Fluid CPU ready"))),
        "Failed to use {device} with {preset}: {diagnostics:?}"
    );
    for (ms, line) in log {
        let event: Value = serde_json::from_str(&line)?;
        if event["progress"] == 1.0 {
            if event["engine"] == "speech" {
                speech.get_or_insert(ms);
            } else if event["engine"] == "translation" {
                translation.get_or_insert(ms);
            }
        }
        if event["final"] == true {
            routes.push(event["route"].as_str().map(str::to_owned));
        }
        if event["translated"] == true {
            first.get_or_insert(ms);
            translated.push(event["id"].as_u64().context("Missing caption ID")?);
        }
    }
    ensure!(
        routes == [Some("es-en".into()), Some("en-es".into()), None],
        "Check the ES/EN/FR input"
    );
    translated.sort_unstable();
    ensure!(translated == [1, 2], "Missing translation");
    let speech = speech.context("Speech never ready")?;
    let mt = translation.context("Translation never ready")?;
    Ok([
        speech,
        mt,
        speech.max(mt),
        first.context("No translation")?,
        total,
    ])
}

#[test]
#[ignore = "requires a prepared model pair, CAPTIONS_WAV (ES/EN/FR) and optional Vulkan"]
fn fresh_process() -> Result<()> {
    let current = PathBuf::from(env!("CARGO_BIN_EXE_live-captions"));
    let wav = PathBuf::from(std::env::var("CAPTIONS_WAV")?);
    let baseline = std::env::var_os("CAPTIONS_BASELINE").map(PathBuf::from);
    let preset = std::env::var("CAPTIONS_PRESET").unwrap_or_else(|_| "tiny".into());
    let samples = std::env::var("CAPTIONS_RUNS")
        .unwrap_or_else(|_| "3".into())
        .parse::<usize>()?;
    ensure!(
        samples > 0 && samples % 2 == 1,
        "Use a positive odd CAPTIONS_RUNS"
    );
    let devices = std::env::var("CAPTIONS_DEVICES").unwrap_or_else(|_| "cpu,vulkan".into());
    for device in devices.split(',') {
        ensure!(matches!(device, "cpu" | "vulkan"));
        let mut programs = vec![("current", current.as_path(), vec![])];
        if let Some(old) = &baseline {
            programs.insert(0, ("baseline", old.as_path(), vec![]));
        }
        for _ in 0..samples {
            for (name, binary, runs) in &mut programs {
                let row = run(binary, device, &wav, &preset)?;
                println!("{device} {preset} {name} ms={row:?}");
                runs.push(row);
            }
            programs.reverse();
        }
        for (name, _, runs) in programs {
            let medians: [u128; 5] = std::array::from_fn(|i| {
                let mut values = runs.iter().map(|row| row[i]).collect::<Vec<_>>();
                values.sort_unstable();
                values[samples / 2]
            });
            println!("{device} {preset} {name} median_ms [speech,mt,both,first,total]={medians:?}");
        }
    }
    Ok(())
}
