use super::{Config, Result, Simple, FRAME};
use anyhow::{ensure, Context};
use std::{
    io::Read,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::Duration,
};

pub enum Input {
    Pulse(Simple),
    PipeWire(Child, mpsc::Receiver<[u8; FRAME * 2]>),
}
impl Drop for Input {
    fn drop(&mut self) {
        if let Self::PipeWire(child, _) = self {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

fn target(device: &str) -> Option<String> {
    let dump = Command::new("pw-dump").output().ok()?;
    let entries: Vec<serde_json::Value> = serde_json::from_slice(&dump.stdout).ok()?;
    let name = if device == "default" {
        entries
            .iter()
            .filter_map(|e| e["metadata"].as_array())
            .flatten()
            .find(|v| v["key"] == "default.audio.sink")?["value"]["name"]
            .as_str()?
    } else {
        device.strip_suffix(".monitor").unwrap_or(device)
    };
    for entry in &entries {
        let props = &entry["info"]["props"];
        if props["media.class"] == "Audio/Sink" && props["node.name"] == name {
            return Some(name.to_owned());
        }
        if props["media.class"] == "Stream/Output/Audio"
            && device.strip_prefix("app:").is_some_and(|id| {
                props["object.serial"]
                    .as_u64()
                    .is_some_and(|n| n.to_string() == id)
            })
        {
            return device.strip_prefix("app:").map(str::to_owned);
        }
    }
    None
}

impl Input {
    pub fn open(cfg: &Config, remote: bool) -> Result<Self> {
        if !remote {
            return Ok(Self::Pulse(super::pulse(&cfg.mic)?));
        }
        let device = cfg.input.system.as_str();
        if let Some(node) = target(device) {
            if let Ok(mut child) = Command::new("pw-record")
                .args([
                    "--raw",
                    "--rate",
                    "16000",
                    "--channels",
                    "1",
                    "--format",
                    "s16",
                    "--latency",
                    "32ms",
                    "--target",
                    &node,
                    "-P",
                    "{ stream.capture.sink = true node.dont-reconnect = true }",
                    "-",
                ])
                .stdout(Stdio::piped())
                .spawn()
            {
                let mut stdout = child.stdout.take().unwrap();
                let (tx, rx) = mpsc::sync_channel(4);
                thread::spawn(move || {
                    let mut frame = [0; FRAME * 2];
                    while stdout.read_exact(&mut frame).is_ok() && tx.send(frame).is_ok() {}
                });
                return Ok(Self::PipeWire(child, rx));
            }
        }
        ensure!(
            device == "default" || device.ends_with(".monitor"),
            "Unavailable PipeWire target {device}"
        );
        Ok(Self::Pulse(super::pulse(if device == "default" {
            "@DEFAULT_MONITOR@"
        } else {
            device
        })?))
    }
    pub fn read(&self, running: &impl Fn() -> bool) -> Result<Option<[u8; FRAME * 2]>> {
        match self {
            Self::Pulse(input) => {
                let mut raw = [0; FRAME * 2];
                input
                    .read(&mut raw)
                    .map_err(|e| anyhow::anyhow!("PulseAudio: {e}"))?;
                Ok(Some(raw))
            }
            Self::PipeWire(_, rx) => {
                while running() {
                    match rx.recv_timeout(Duration::from_millis(75)) {
                        Ok(frame) => return Ok(Some(frame)),
                        Err(mpsc::RecvTimeoutError::Timeout) => continue,
                        Err(e) => return Err(e).context("PipeWire capture ended"),
                    }
                }
                Ok(None)
            }
        }
    }
}
