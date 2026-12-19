use anyhow::Result;
use serde_json::{json, Value};
use std::process::Command;

#[test]
#[ignore = "requires prepared Fluid and Tiny models, ONNX Runtime and an ES/EN/FR replay WAV"]
fn replay() -> Result<()> {
    let home = tempfile::tempdir()?;
    let audio = std::env::var_os("CAPTIONS_WAV").expect("set CAPTIONS_WAV to the test file");
    let output = Command::new(env!("CARGO_BIN_EXE_live-captions"))
        .env("XDG_CONFIG_HOME", home.path())
        .args(["--metrics", "--no-overlay", "--no-partials", "--file"])
        .arg(audio)
        .output()?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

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
