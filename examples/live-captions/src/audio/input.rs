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

pub(super) fn graph() -> Option<Vec<serde_json::Value>> {
    let dump = Command::new("pw-dump").output().ok()?;
    serde_json::from_slice(&dump.stdout).ok()
}

pub(super) fn playback_serial(props: &serde_json::Value) -> Option<u64> {
    if props["media.class"] != "Stream/Output/Audio" {
        return None;
    }
    props["object.serial"].as_u64()
}

fn target(device: &str) -> Option<String> {
    let entries = graph()?;
    if let Some(serial) = device.strip_prefix("app:") {
        let id = serial.parse::<u64>().ok()?;
        return entries
            .iter()
            .any(|node| playback_serial(&node["info"]["props"]) == Some(id))
            .then(|| id.to_string());
    }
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
            !device.starts_with("app:"),
            "{}",
            crate::i18n::tr(
                "Application audio unavailable. Play audio, refresh the list and select the application again. Check pw-dump and pw-record.",
                "Audio de aplicación no disponible. Reproduce audio, actualiza la lista y vuelve a elegir la aplicación. Comprueba pw-dump y pw-record."
            )
        );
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
