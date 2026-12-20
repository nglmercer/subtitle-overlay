use gtk::{gio, prelude::*};
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

#[derive(Debug)]
pub struct Application {
    pub id: String,
    pub name: String,
    pub icon: String,
}

#[derive(Clone)]
struct Identity {
    name: String,
    icon: Option<String>,
}

fn desktop_apps() -> HashMap<String, Identity> {
    let mut index = HashMap::new();
    for app in gio::AppInfo::all() {
        let identity = Identity {
            name: app.display_name().to_string(),
            icon: app
                .icon()
                .and_then(|icon| icon.to_string())
                .map(String::from),
        };
        // D-Bus activated desktop entries can omit Exec entirely.
        let command = app.commandline().unwrap_or_default();
        let line = command.to_string_lossy();
        let exe = Path::new(
            line.split_whitespace()
                .next()
                .unwrap_or_default()
                .trim_matches('"'),
        );
        let id = app.id().unwrap_or_default();
        for key in [
            id.trim_end_matches(".desktop"),
            exe.file_name().and_then(|s| s.to_str()).unwrap_or_default(),
            &identity.name,
        ] {
            if !generic(key) {
                index
                    .entry(key.to_lowercase())
                    .or_insert_with(|| identity.clone());
            }
        }
    }
    index
}

fn generic(name: &str) -> bool {
    name.is_empty()
        || name.starts_with("cpal-")
        || name.starts_with("ALSA ")
        || matches!(
            name,
            "pipewire"
                | "pipewire-pulse"
                | "pulseaudio"
                | "python"
                | "python3"
                | "node"
                | "electron"
                | "java"
                | "env"
                | "sh"
                | "bash"
                | "bwrap"
                | "Web Content"
                | "AudioIPC Server"
        )
}

fn process(pid: u64) -> Option<(String, u64)> {
    let dir = Path::new("/proc").join(pid.to_string());
    let status = fs::read_to_string(dir.join("status")).ok()?;
    let field = |key: &str| {
        status
            .lines()
            .find_map(|line| line.strip_prefix(key))
            .map(str::trim)
    };
    let parent = field("PPid:")?.parse().ok()?;
    let name = fs::read_link(dir.join("exe"))
        .ok()
        .and_then(|path| path.file_name()?.to_str().map(str::to_owned))
        .or_else(|| field("Name:").map(str::to_owned))?;
    Some((name, parent))
}

fn resolve(
    props: &Value,
    apps: &HashMap<String, Identity>,
    lookup: impl Fn(u64) -> Option<(String, u64)>,
) -> Identity {
    let reported = props["application.name"].as_str().unwrap_or_default();
    for name in [
        props["application.id"].as_str().unwrap_or_default(),
        reported,
    ] {
        if let Some(app) = apps.get(&name.trim_end_matches(".desktop").to_lowercase()) {
            return app.clone();
        }
    }
    let pid = &props["application.process.id"];
    let mut pid = pid
        .as_u64()
        .or_else(|| pid.as_str()?.parse().ok())
        .unwrap_or_default();
    let mut binary = None;
    for _ in 0..6 {
        if pid <= 1 {
            break;
        }
        let Some((exe, parent)) = lookup(pid) else {
            break;
        };
        if matches!(
            exe.as_str(),
            "systemd"
                | "plasmashell"
                | "gnome-shell"
                | "konsole"
                | "xterm"
                | "bash"
                | "zsh"
                | "fish"
                | "sh"
        ) {
            break;
        }
        if let Some(app) = apps.get(&exe.to_lowercase()) {
            return app.clone();
        }
        if !generic(&exe) {
            binary.get_or_insert(exe);
        }
        pid = parent;
    }
    let name = [
        Some(reported),
        binary.as_deref(),
        props["application.process.binary"].as_str(),
        props["node.description"].as_str(),
        props["node.name"].as_str(),
    ]
    .into_iter()
    .flatten()
    .find(|name| !generic(name))
    .unwrap_or("PipeWire");
    Identity {
        name: name.into(),
        icon: None,
    }
}

pub(super) fn applications() -> Vec<Application> {
    let apps = desktop_apps();
    let mut list = Vec::new();
    for node in super::input::graph().unwrap_or_default() {
        let props = &node["info"]["props"];
        let Some(serial) = super::input::playback_serial(props) else {
            continue;
        };
        let app = resolve(props, &apps, process);
        let icon = props["application.icon-name"]
            .as_str()
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .or(app.icon)
            .unwrap_or_else(|| "audio-x-generic-symbolic".into());
        let media = props["media.name"]
            .as_str()
            .filter(|title| !title.is_empty() && *title != app.name && !generic(title));
        let name = match media {
            Some(title) => format!("{} · {title}", app.name),
            None => app.name,
        };
        list.push(Application {
            id: format!("app:{serial}"),
            name,
            icon,
        });
    }
    list.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    let mut unique = Vec::new();
    for group in list.chunk_by(|a, b| a.name == b.name) {
        for app in group {
            let mut name = app.name.clone();
            if group.len() > 1 {
                name.push_str(&format!(" · #{}", &app.id[4..]));
            }
            unique.push(Application {
                id: app.id.clone(),
                name,
                icon: app.icon.clone(),
            });
        }
    }
    unique
}

#[test]
fn resolves_audio_helper_parent() {
    let apps = HashMap::from([(
        "serein".into(),
        Identity {
            name: "Serein".into(),
            icon: Some("serein".into()),
        },
    )]);
    let props =
        serde_json::json!({"application.name":"cpal-pulseaudio-87","application.process.id":"87"});
    let app = resolve(&props, &apps, |pid| match pid {
        87 => Some(("helper".into(), 42)),
        42 => Some(("serein".into(), 1)),
        _ => None,
    });
    assert_eq!(app.name, "Serein");
    assert_eq!(app.icon.as_deref(), Some("serein"));
}
