"""Inspect the Qt app on private AT-SPI and display servers."""

import contextlib
import os
import subprocess as sp
import sys
import time
from pathlib import Path

import dbus.service
import gi
from dbus.mainloop.glib import DBusGMainLoop

runtime = Path(os.environ["XDG_RUNTIME_DIR"])
assert (runtime / "isolated-overlay-test").is_file()
assert os.environ.get("DBUS_SESSION_BUS_ADDRESS")
os.environ.update(
    QT_LINUX_ACCESSIBILITY_ALWAYS_ON="1",
    QT_QPA_PLATFORMTHEME="generic",
    GIO_USE_VFS="local",
)
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi, GLib


class PrivateBus(dbus.service.Object):
    @dbus.service.method("org.a11y.Bus", out_signature="s")
    def GetAddress(self):
        return os.environ["AT_SPI_BUS_ADDRESS"]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, interface, name):
        return dbus.Boolean(True, variant_level=1)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, interface):
        return {
            name: self.Get(interface, name)
            for name in ("IsEnabled", "ScreenReaderEnabled")
        }


if sys.argv[1:] == ["bus"]:
    DBusGMainLoop(set_as_default=True)
    name = dbus.service.BusName("org.a11y.Bus", dbus.SessionBus(), do_not_queue=True)
    private = PrivateBus(name, "/org/a11y/bus")
    print("ready", flush=True)
    GLib.MainLoop().run()
    sys.exit(0)


@contextlib.contextmanager
def address_service():
    with sp.Popen([sys.executable, __file__, "bus"], stdout=sp.PIPE) as process:
        try:
            assert process.stdout.readline() == b"ready\n"
            yield
        finally:
            process.terminate()


def pump():
    context = GLib.MainContext.default()
    while context.pending():
        context.iteration(False)
    time.sleep(0.04)


def wait(predicate):
    for _ in range(150):
        pump()
        result = predicate()
        if result:
            return result
    raise TimeoutError(predicate)


def walk(node):
    yield node
    if node.get_role() in (Atspi.Role.LIST, Atspi.Role.MENU):
        return
    for index in range(node.get_child_count()):
        child = node.get_child_at_index(index)
        if child:
            yield from walk(child)


def check():
    Atspi.init()
    desktop = Atspi.get_desktop(0)
    root = wait(
        lambda: next(
            (
                app
                for app in walk(desktop)
                if app.get_role() == Atspi.Role.APPLICATION
                and app.get_name() == "Subtítulos en vivo"
            ),
            None,
        )
    )

    def find(name):
        return next((node for node in walk(root) if node.get_name() == name), None)

    wait(lambda: find("Vista previa"))
    controls = list(walk(root))

    def names(role):
        return {node.get_name() for node in controls if node.get_role() == role}

    assert names(Atspi.Role.PAGE_TAB) == {
        "Voz y traducción",
        "Texto",
        "Pantalla",
        "Motor local",
    }
    assert {
        "Micrófono",
        "Fuente",
        "Monitor",
        "Carpeta de Fluid Captions",
        "Carpeta de Modelos",
    } <= names(Atspi.Role.TEXT)
    assert {
        "Tamaño",
        "Contorno",
        "Máximo de líneas",
        "Margen",
        "Ancho máximo",
        "Duración",
        "Intervalo de avances",
    } <= names(Atspi.Role.SPIN_BUTTON)
    assert {
        "Elegir carpeta de Modelos",
        "Elegir carpeta de Fluid Captions",
        "Color · Original · #ffffff",
        "Color · Traducción · #91e7ff",
        "Iniciar micrófono",
        "Guardar",
        "Vista previa",
        "Salir",
    } <= names(Atspi.Role.PUSH_BUTTON)
    assert {
        "Mostrar mientras hablo",
        "Traducir fragmentos estables (experimental)",
    } <= names(Atspi.Role.CHECK_BOX)
    assert {
        node.get_description().split(" · ")[0]
        for node in controls
        if node.get_role() == Atspi.Role.COMBO_BOX
    } == {
        "Micrófono",
        "Mostrar",
        "Modelo de traducción",
        "Fuente",
        "Monitor",
        "Posición",
        "Sistema gráfico",
    }
    assert (
        find("Muestra de texto").get_description()
        == "Buenos días a todos. Good morning, everyone."
    )
    messages = []
    listener = Atspi.EventListener.new(
        lambda event: messages.append(str(event.any_data))
    )
    listener.register("object:announcement")

    def press(name):
        button = find(name)
        assert button.get_role() == Atspi.Role.PUSH_BUTTON
        assert button.get_n_actions() >= 1 and button.do_action(0)

    profile = runtime / "subtitle-overlay/config.toml"
    assert not profile.exists()
    press("Vista previa")
    wait(lambda: find("Vista previa · Micrófono apagado"))
    assert not profile.exists()
    press("Guardar")
    wait(profile.is_file)
    wait(lambda: find("Ajustes guardados en " + str(profile)))
    wait(
        lambda: (
            "Vista previa · Micrófono apagado" in messages
            and "Ajustes guardados en " + str(profile) in messages
        )
    )
    print("Verified preview and save announcements")
    listener.deregister("object:announcement")
    print("PASS AT-SPI controls, preview without microphone and save")


with sp.Popen(
    [
        "dbus-daemon",
        "--nofork",
        "--config-file=/usr/share/defaults/at-spi2/accessibility.conf",
        "--print-address=1",
    ],
    stdout=sp.PIPE,
    text=True,
) as bus:
    try:
        os.environ["AT_SPI_BUS_ADDRESS"] = bus.stdout.readline().strip()
        with (
            address_service(),
            sp.Popen(
                [".venv/bin/python", "examples/live-captions/live-captions-gui"]
            ) as app,
        ):
            try:
                check()
            finally:
                app.terminate()
                app.wait(timeout=8)
    finally:
        bus.terminate()
        bus.wait(timeout=5)
