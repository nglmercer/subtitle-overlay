use anyhow::Result;
use serde_json::{json, Value};
use std::process::Command;

#[test]
fn desktop_entry_includes_both_languages() -> Result<()> {
    let home = tempfile::tempdir()?;
    let install = Command::new(env!("CARGO_BIN_EXE_live-captions"))
        .env("XDG_DATA_HOME", home.path())
        .env("XDG_CONFIG_HOME", home.path())
        .arg("install")
        .output()?;
    assert!(install.status.success());
    let file = home
        .path()
        .join("applications/io.github.nglmercer.SubtitleOverlay.desktop");
    let entry = std::fs::read_to_string(file)?;
    assert!(entry.lines().any(|line| line == "Name=Live Captions"));
    assert!(entry
        .lines()
        .any(|line| line == "Name[es]=Subtítulos en vivo"));
    assert!(entry.contains("Comment=") && entry.contains("Comment[es]="));
    Ok(())
}

#[test]
fn profile_language_overrides_locale_in_help_and_errors() -> Result<()> {
    let home = tempfile::tempdir()?;
    let profile = home.path().join("profile.toml");
    for (language, locale, title, error) in [
        ("es", "en_US", "Subtítulos en vivo", "Falta el archivo"),
        ("en", "es_PE", "Live Captions", "Missing file"),
        ("system", "es_ES", "Subtítulos en vivo", "Falta el archivo"),
        ("system", "en_US", "Live Captions", "Missing file"),
    ] {
        std::fs::write(&profile, format!("language = \"{language}\""))?;
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_live-captions"));
        cmd.env("LANGUAGE", locale).arg("--config").arg(&profile);
        let help = cmd.arg("--help").output()?;
        assert!(help.status.success());
        let usage = String::from_utf8(help.stdout)?;
        assert!(
            usage.contains(title) && usage.contains("--no-overlay"),
            "{usage}"
        );
        let verify = Command::new(env!("CARGO_BIN_EXE_live-captions"))
            .env("LANGUAGE", locale)
            .arg("--config")
            .arg(&profile)
            .arg("verify")
            .arg("--models")
            .arg(home.path())
            .output()?;
        assert!(!verify.status.success());
        let message = String::from_utf8(verify.stderr)?;
        assert!(message.contains(error), "{message}");
    }
    Ok(())
}

#[test]
#[ignore = "requires prepared Fluid and Tiny models, ONNX Runtime and an ES/EN/FR replay WAV"]
fn replay() -> Result<()> {
    verify("cpu", false)
}

#[test]
#[ignore = "requires the replay WAV, models and a Vulkan Fluid installation"]
fn vulkan() -> Result<()> {
    verify("vulkan", false)
}

#[test]
#[ignore = "requires the replay WAV and local CPU models"]
fn missing_vulkan_uses_cpu() -> Result<()> {
    verify("vulkan", true)
}

fn verify(device: &str, missing: bool) -> Result<()> {
    let home = tempfile::tempdir()?;
    let audio = std::env::var_os("CAPTIONS_WAV").expect("set CAPTIONS_WAV to the test file");
    let mut command = Command::new(env!("CARGO_BIN_EXE_live-captions"));
    if missing {
        command.env("FLUID_DIR", home.path());
    }
    // Exercise the automatic GPU probe (including the missing-install case).
    if device == "cpu" {
        command.args(["--speech-device", "cpu"]);
    }
    let output = command
        .env("LANGUAGE", if device == "cpu" { "es" } else { "en" })
        .env("XDG_CONFIG_HOME", home.path())
        .args(["--metrics", "--no-overlay", "--no-partials", "--file"])
        .arg(audio)
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let report = String::from_utf8_lossy(&output.stderr);
    let expected = if missing {
        "Fluid CPU ready"
    } else if device == "vulkan" {
        "Fluid Vulkan ready"
    } else {
        "Fluid CPU listo"
    };
    assert!(report.contains(expected), "{report}");
    assert_eq!(report.contains("switching to CPU"), missing);
    let mut finals = Vec::new();
    let mut translated = Vec::new();
    let mut ready = [false; 2];
    for line in std::str::from_utf8(&output.stdout)?.lines() {
        let event: Value = serde_json::from_str(line)?;
        if event["final"] == true {
            finals.push(json!([event["id"], event["route"]]));
        } else if event["translated"] == true {
            translated.push(event["id"].as_u64().unwrap());
        } else if event["progress"] == 1.0 {
            match event["engine"].as_str() {
                Some("speech") => ready[0] = true,
                Some("translation") => ready[1] = true,
                _ => panic!("Unknown engine"),
            }
        }
    }
    assert_eq!(ready, [true, true]);
    assert_eq!(
        finals,
        [json!([1, "es-en"]), json!([2, "en-es"]), json!([3, null])]
    );
    assert_eq!(translated, [1, 2]);
    Ok(())
}
