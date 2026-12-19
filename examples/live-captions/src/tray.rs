use crate::desktop::Action;
use ksni::{menu::StandardItem, MenuItem, Tray};
use std::sync::mpsc::Sender;

pub struct Indicator {
    pub tx: Sender<Action>,
    pub active: bool,
}
impl Tray for Indicator {
    fn id(&self) -> String {
        "subtitle-overlay".into()
    }
    fn title(&self) -> String {
        "Subtítulos en vivo".into()
    }
    fn icon_name(&self) -> String {
        if self.active {
            "audio-input-microphone"
        } else {
            "preferences-desktop-accessibility"
        }
        .into()
    }
    fn activate(&mut self, _: i32, _: i32) {
        let _ = self.tx.send(Action::Open);
    }
    fn watcher_offline(&self, _: ksni::OfflineReason) -> bool {
        let _ = self.tx.send(Action::Offline);
        true
    }
    fn watcher_online(&self) {
        let _ = self.tx.send(Action::Online);
    }
    fn menu(&self) -> Vec<MenuItem<Self>> {
        [
            ("Abrir ajustes", Action::Open),
            (
                if self.active {
                    "Detener micrófono"
                } else {
                    "Iniciar micrófono"
                },
                Action::Toggle,
            ),
            ("Vista previa", Action::Preview),
            ("Salir", Action::Exit),
        ]
        .into_iter()
        .map(|(label, action)| {
            StandardItem {
                label: label.to_string(),
                activate: Box::new(move |tray: &mut Self| {
                    let _ = tray.tx.send(action);
                }),
                ..Default::default()
            }
            .into()
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ksni::blocking::TrayMethods;
    use std::{process::Command, sync::mpsc, time::Duration};

    struct Watcher(Sender<String>);

    #[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
    impl Watcher {
        fn register_status_notifier_item(&self, service: &str) {
            let _ = self.0.send(service.to_owned());
        }
        #[zbus(property)]
        fn is_status_notifier_host_registered(&self) -> bool {
            true
        }
    }

    #[test]
    #[ignore = "requires dbus-run-session"]
    fn private_panel() -> anyhow::Result<()> {
        if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
            && std::env::var_os("OVERLAY_TEST_BUS").is_some()
        {
            let (registered, items) = mpsc::channel();
            let connection = zbus::blocking::connection::Builder::session()?
                .name("org.kde.StatusNotifierWatcher")?
                .serve_at("/StatusNotifierWatcher", Watcher(registered))?
                .build()?;
            let (tx, actions) = mpsc::channel();
            let indicator = Indicator { tx, active: false }.spawn()?;
            let name = items.recv_timeout(Duration::from_secs(3))?;
            let item = zbus::blocking::Proxy::new(
                &connection,
                name.as_str(),
                "/StatusNotifierItem",
                "org.kde.StatusNotifierItem",
            )?;
            assert_eq!(item.get_property::<String>("Id")?, "subtitle-overlay");
            item.call::<_, _, ()>("Activate", &(0i32, 0i32))?;
            assert!(matches!(
                actions.recv_timeout(Duration::from_secs(2))?,
                Action::Open
            ));
            assert_eq!(indicator.update(|tray| tray.menu().len()), Some(4));
            indicator.shutdown().wait();
        } else {
            let status = Command::new("dbus-run-session")
                .env("OVERLAY_TEST_BUS", "1")
                .arg("--")
                .arg(std::env::current_exe()?)
                .args(["--ignored", "--exact", "tray::tests::private_panel"])
                .status()?;
            assert!(status.success());
        }
        Ok(())
    }
}
