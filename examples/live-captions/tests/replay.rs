use anyhow::Result;
use serde_json::{json, Value};
use std::process::Command;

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
    let expected = if device == "vulkan" && !missing {
        "Fluid Vulkan listo"
    } else {
        "Fluid CPU listo"
    };
    assert!(report.contains(expected), "{report}");
    assert_eq!(report.contains("Vulkan falló"), missing);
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
