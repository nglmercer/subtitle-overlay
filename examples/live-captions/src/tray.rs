use crate::{desktop::Action, i18n::tr};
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
        tr("Live Captions", "Subtítulos en vivo").into()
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
            (tr("Open settings", "Abrir ajustes"), Action::Open),
            (
                if self.active {
                    tr("Stop microphone", "Detener micrófono")
                } else {
                    tr("Start microphone", "Iniciar micrófono")
                },
                Action::Toggle,
            ),
            (tr("Test overlay", "Probar en pantalla"), Action::Preview),
            (tr("Quit", "Salir"), Action::Exit),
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
    use crate::i18n::Language;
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
            Language::Spanish.activate();
            let indicator = Indicator { tx, active: false }.spawn()?;
            let name = items.recv_timeout(Duration::from_secs(3))?;
            // Read the live service after NewTitle, bypassing the proxy's property cache.
            let item: zbus::blocking::Proxy<'_> = zbus::blocking::proxy::Builder::new(&connection)
                .destination(name.as_str())?
                .path("/StatusNotifierItem")?
                .interface("org.kde.StatusNotifierItem")?
                .cache_properties(zbus::proxy::CacheProperties::No)
                .build()?;
            assert_eq!(item.get_property::<String>("Id")?, "subtitle-overlay");
            item.call::<_, _, ()>("Activate", &(0i32, 0i32))?;
            assert!(matches!(
                actions.recv_timeout(Duration::from_secs(2))?,
                Action::Open
            ));
            assert_eq!(item.get_property::<String>("Title")?, "Subtítulos en vivo");
            let menu = zbus::blocking::Proxy::new(
                &connection,
                name.as_str(),
                "/MenuBar",
                "com.canonical.dbusmenu",
            )?;
            let labels = || -> anyhow::Result<Vec<String>> {
                type Properties = std::collections::HashMap<String, zbus::zvariant::OwnedValue>;
                let entries: Vec<(i32, Properties)> =
                    menu.call("GetGroupProperties", &(Vec::<i32>::new(), vec!["label"]))?;
                Ok(entries
                    .into_iter()
                    .filter_map(|(_, mut props)| props.remove("label"))
                    .map(String::try_from)
                    .collect::<Result<_, _>>()?)
            };
            assert_eq!(
                labels()?,
                [
                    "Abrir ajustes",
                    "Iniciar micrófono",
                    "Probar en pantalla",
                    "Salir"
                ]
            );
            Language::English.activate();
            assert!(indicator.update(|_| ()).is_some());
            assert_eq!(item.get_property::<String>("Title")?, "Live Captions");
            assert_eq!(
                labels()?,
                ["Open settings", "Start microphone", "Test overlay", "Quit"]
            );
            assert!(indicator.update(|tray| tray.active = true).is_some());
            assert_eq!(labels()?[1], "Stop microphone");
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
