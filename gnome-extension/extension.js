import Clutter from 'gi://Clutter';
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Graphene from 'gi://Graphene';
import St from 'gi://St';

import { Extension } from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

import { DropTermApp } from './app.js';
import { CONTRACT } from './contract.js';
import { WindowManager } from './window.js';

/**
 * The session bus as `DropTermApp` reads it (the object's contract is
 * at the top of `app.js`), over Gio. Every answer comes back from the
 * main loop later: the Shell's main thread is the compositor's, so
 * nothing here waits on a reply.
 *
 * The shapes follow the GJS guide's D-Bus chapter
 * (https://gjs.guide/guides/gio/dbus.html): `Gio.bus_watch_name` returns
 * the id that `Gio.bus_unwatch_name` takes; `Gio.DBusProxy.new_for_bus`
 * is the constructor that does not block the main loop; and
 * `g-properties-changed` hands the changed properties as a
 * `GLib.Variant`, which is handed on as it is: their values are
 * variants even after `deepUnpack()`, so `app.js` unpacks them, where
 * node can test it.
 *
 * @param {{ warn(message: string): void }} log
 */
function sessionBus(log) {
    return {
        watchName(busName, { onAppeared, onVanished }) {
            return Gio.bus_watch_name(
                Gio.BusType.SESSION,
                busName,
                Gio.BusNameWatcherFlags.NONE,
                (_connection, _name, owner) => onAppeared(owner),
                () => onVanished(),
            );
        },

        unwatchName(watchId) {
            Gio.bus_unwatch_name(watchId);
        },

        ownerPid(ownerName, answer) {
            Gio.DBus.session.call(
                'org.freedesktop.DBus',
                '/org/freedesktop/DBus',
                'org.freedesktop.DBus',
                'GetConnectionUnixProcessID',
                new GLib.Variant('(s)', [ownerName]),
                new GLib.VariantType('(u)'),
                Gio.DBusCallFlags.NONE,
                -1,
                null,
                (connection, result) => {
                    let pid;
                    try {
                        [pid] = connection.call_finish(result).deepUnpack();
                    } catch (error) {
                        log.warn(
                            `dropterm extension: the bus named no pid for ${ownerName}: ${error.message}`,
                        );
                        return;
                    }
                    answer(pid);
                },
            );
        },

        watchProperties(busName, objectPath, onChange) {
            const watch = { proxy: null, handler: 0, destroyed: false };
            const deliver = (changed, invalidated) => {
                if (!watch.destroyed) {
                    onChange(changed, invalidated);
                }
            };
            Gio.DBusProxy.new_for_bus(
                Gio.BusType.SESSION,
                Gio.DBusProxyFlags.NONE,
                null,
                busName,
                objectPath,
                CONTRACT.interface,
                null,
                (_source, result) => {
                    let proxy;
                    try {
                        proxy = Gio.DBusProxy.new_for_bus_finish(result);
                    } catch (error) {
                        if (!watch.destroyed) {
                            log.warn(
                                `dropterm extension: following ${busName} failed: ${error.message}`,
                            );
                        }
                        return;
                    }
                    // The extension was disabled while the proxy was being
                    // built: there is nothing left to hand it to.
                    if (watch.destroyed) {
                        proxy.run_dispose();
                        return;
                    }
                    watch.proxy = proxy;
                    watch.handler = proxy.connect(
                        'g-properties-changed',
                        (_p, changed, invalidated) => {
                            deliver(changed, invalidated);
                        },
                    );
                    // A proxy caches its properties as it is built, and that
                    // first load can precede this handler. The cached values
                    // are handed over once, so the first read does not depend
                    // on which of the two came first.
                    const cached = {};
                    for (const name of proxy.get_cached_property_names() ?? []) {
                        cached[name] = proxy.get_cached_property(name);
                    }
                    deliver(cached, []);
                },
            );
            return {
                reread(names) {
                    const proxy = watch.proxy;
                    if (!proxy || watch.destroyed) {
                        return;
                    }
                    for (const name of names) {
                        proxy.call(
                            'org.freedesktop.DBus.Properties.Get',
                            new GLib.Variant('(ss)', [CONTRACT.interface, name]),
                            Gio.DBusCallFlags.NONE,
                            -1,
                            null,
                            (source, result) => {
                                let value;
                                try {
                                    // The reply is `(v)`: its one child, as it is.
                                    value = source.call_finish(result).get_child_value(0);
                                } catch (error) {
                                    if (!watch.destroyed) {
                                        log.warn(
                                            `dropterm extension: DropTerm did not answer a read of ${name}: ${error.message}`,
                                        );
                                    }
                                    return;
                                }
                                deliver({ [name]: value }, []);
                            },
                        );
                    }
                },

                destroy() {
                    watch.destroyed = true;
                    const proxy = watch.proxy;
                    if (!proxy) {
                        return;
                    }
                    proxy.disconnect(watch.handler);
                    // The handler and the proxy hold each other. `run_dispose`
                    // lets both go (the GJS guide's memory-management page).
                    proxy.run_dispose();
                    watch.proxy = null;
                },
            };
        },
    };
}

/**
 * The Shell as the slide needs it: `WindowManager`'s third argument,
 * built here because this is the one file that may name a Shell type.
 * Every member goes through public API. The compositor tells the Shell
 * what it maps and destroys through `global.window_manager`; the
 * timeline is one `Clutter.Timeline` on the actor, its `new-frame`
 * handing the elapsed milliseconds; the clip is the actor's own
 * `clip-rect`, in the actor's coordinates. Nothing is connected until
 * `play` is called, which happens only for a window that slides.
 */
function slideShell() {
    return {
        windowManager: global.window_manager,

        animationsEnabled: () => St.Settings.get().enable_animations,

        // The Shell animates a window while the overview is closing,
        // so the slide does too.
        overviewVisible: () => Main.overview.visible && !Main.overview.closing,

        skipEffect: (actor) => Main.wm.skipNextEffect(actor),

        monitorRect: (window) => {
            const monitor = Main.layoutManager.monitors[window.get_monitor()];
            return (
                monitor && {
                    x: monitor.x,
                    y: monitor.y,
                    width: monitor.width,
                    height: monitor.height,
                }
            );
        },

        play: (actor, durationMs, { frame, done }) => {
            const timeline = new Clutter.Timeline({ duration: durationMs, actor });
            const frameId = timeline.connect('new-frame', (_timeline, elapsedMs) =>
                frame(elapsedMs),
            );
            const doneId = timeline.connect('completed', () => done());
            timeline.start();
            return {
                stop: () => {
                    timeline.disconnect(frameId);
                    timeline.disconnect(doneId);
                    timeline.stop();
                },
            };
        },

        clip: (actor, rect) => {
            actor.clip_rect =
                rect &&
                new Graphene.Rect({
                    origin: new Graphene.Point({ x: rect.x, y: rect.y }),
                    size: new Graphene.Size({ width: rect.width, height: rect.height }),
                });
        },
    };
}

/**
 * DropTerm's GNOME Shell companion: the extension's entry, and the
 * only file that imports a Shell resource. Everything it does lives in
 * `app.js`, `window.js`, and `slide.js`, which name no Shell type and
 * are tested under node.
 *
 * Nothing is created and no signal is connected before `enable()`, and
 * `disable()` undoes all of it, as the Shell's review guidelines hold
 * extensions to. The extension never starts, owns, or stops the
 * DropTerm process: it only places and slides a window that is already
 * there.
 */
export default class DropTermExtension extends Extension {
    #log = null;
    #app = null;
    #windows = null;
    #windowCreated = 0;

    enable() {
        this.#log = this.getLogger();
        this.#app = new DropTermApp({ bus: sessionBus(this.#log), log: this.#log }, CONTRACT);
        this.#windows = new WindowManager(
            {
                display: global.display,
                layoutManager: Main.layoutManager,
                slide: slideShell(),
            },
            this.#app,
            this.#log,
        );
        this.#windowCreated = global.display.connect('window-created', (_display, window) =>
            this.#windows.onWindowCreated(window),
        );
        this.#windows.checkAll();
    }

    disable() {
        global.display.disconnect(this.#windowCreated);
        this.#windowCreated = 0;
        this.#windows.destroy();
        this.#windows = null;
        this.#app.destroy();
        this.#app = null;
        this.#log = null;
    }
}
