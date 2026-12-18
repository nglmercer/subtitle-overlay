import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import St from 'gi://St';
import Cogl from 'gi://Cogl';
import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const service = 'org.gnome.Shell.Extensions.SubtitleOverlay';
const xml = `<node><interface name="${service}">
    <signal name="OutputsChanged"/>
    <method name="Outputs"><arg direction="out" type="a(iiuudb)"/></method>
    <method name="Present"><arg direction="in" type="a(iiuuuuay)"/></method>
</interface></node>`;

export default class SubtitleOverlay extends Extension {
    enable() {
        this.clients = new Map();
        this.object = Gio.DBusExportedObject.wrapJSObject(xml, this);
        this.object.export(Gio.DBus.session, '/org/gnome/Shell/Extensions/SubtitleOverlay');
        this.owner = Gio.bus_own_name_on_connection(Gio.DBus.session, service,
            Gio.BusNameOwnerFlags.NONE, null, () => this.clear());
        this.session = Main.sessionMode.connect('updated', () => this.clear());
        this.monitors = Main.layoutManager.connect('monitors-changed', () => {
            this.clear();
            this.object.emit_signal('OutputsChanged', null);
        });
    }

    Outputs() {
        return Main.layoutManager.monitors.map(m => [
            m.x, m.y, m.width, m.height, global.display.get_monitor_scale(m.index),
            m.index === Main.layoutManager.primaryIndex,
        ]);
    }

    PresentAsync([frames], invocation) {
        const sender = invocation.get_sender();
        const actors = [];
        try {
            if (frames.length > 64 || Main.sessionMode.isLocked || Main.sessionMode.isGreeter)
                throw new Error('Overlay unavailable');
            let total = 0;
            for (const [x, y, width, height, w, h, pixels] of frames) {
                total += pixels.length;
                if (total > 64 * 1024 * 1024 || !w || !h || w > 16384 || h > 16384 ||
                    width > 16384 || height > 16384 || pixels.length !== w * h * 4)
                    throw new Error('Invalid overlay dimensions');
                const content = St.ImageContent.new_with_preferred_size(width, height);
                const context = global.stage.context.get_backend().get_cogl_context();
                content.set_bytes(context, new GLib.Bytes(pixels),
                    Cogl.PixelFormat.BGRA_8888_PRE, w, h, w * 4);
                const actor = new St.Widget({reactive: false, can_focus: false, content});
                actor.set_position(x, y);
                actor.set_size(width, height);
                actors.push(actor);
            }
            this.remove(sender);
            if (actors.length) {
                const watch = Gio.bus_watch_name_on_connection(Gio.DBus.session, sender,
                    Gio.BusNameWatcherFlags.NONE, null, () => this.remove(sender));
                const live = new Set(actors);
                this.clients.set(sender, {watch, actors, live});
                for (const actor of actors) {
                    // Shell may tear down uiGroup before the bus name vanishes.
                    actor.connect('destroy', () => live.delete(actor));
                    Main.uiGroup.add_child(actor);
                }
            }
            invocation.return_value(null);
        } catch (error) {
            if (this.clients.get(sender)?.actors === actors)
                this.remove(sender);
            else
                actors.forEach(actor => actor.destroy());
            invocation.return_dbus_error(service + '.InvalidFrame', error.message);
        }
    }

    remove(sender) {
        const client = this.clients.get(sender);
        if (!client)
            return;
        this.clients.delete(sender);
        Gio.bus_unwatch_name(client.watch);
        for (const actor of client.live)
            actor.destroy();
    }

    clear() {
        for (const sender of this.clients.keys())
            this.remove(sender);
    }

    disable() {
        Main.sessionMode.disconnect(this.session);
        Main.layoutManager.disconnect(this.monitors);
        this.object.unexport();
        Gio.bus_unown_name(this.owner);
        this.clear();
    }
}
