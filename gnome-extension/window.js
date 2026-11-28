import { targetRect } from './geometry.js';

/**
 * The match rule: a window is DropTerm's terminal when it carries one
 * of DropTerm's two app ids, belongs to a process that owns one of the
 * two bus names, and is titled `DropTerm`.
 *
 * The title separates the terminal from Settings ("Settings - DropTerm")
 * and from the untitled About and first-run windows, which share the app
 * id and the pid. The pid is the guard that holds: the compositor reads
 * it from the client's own credentials, so no other program can claim
 * it. The app id and the title are only words a client sets, so neither
 * is trusted on its own.
 *
 * @param {object} window A `Meta.Window`, or a plain object with its three getters.
 * @param {Set<number>} pids The pids behind DropTerm's bus names.
 * @param {{ appId: string, devAppId: string, terminalTitle: string }} contract
 * @returns {boolean}
 */
export function isTerminalWindow(window, pids, contract) {
    const wmClass = window.get_wm_class();
    if (wmClass !== contract.appId && wmClass !== contract.devAppId) {
        return false;
    }
    if (!pids.has(window.get_pid())) {
        return false;
    }
    return window.get_title() === contract.terminalTitle;
}

/**
 * The matcher and the controller of each managed window.
 *
 * A managed window is placed at an edge of the primary monitor's work
 * area, kept above other windows, and shown on every workspace. A
 * window that is on screen is given that shape the moment it matches.
 * A window that is not on screen yet is left alone until the compositor
 * has shown it: the compositor places a window by its own rule the
 * first time it shows it, and that placement replaces whatever
 * position the window had (mutter 48.7, `src/core/window.c`:
 * `meta_window_show` calls `meta_window_force_placement` for a window
 * it has not placed, and `place_window_if_needed` in
 * `src/core/constraints.c` discards the position it was handed). So
 * the extension gives such a window its shape on `shown`, which the
 * compositor emits at the end of that show, after its own placement.
 * `notify::mapped` comes too early for that: the compositor emits it
 * before `meta_window_show` runs, so a move made there is the one the
 * placement replaces.
 *
 * After that, the placement is applied again only on the events that
 * can move the target: a change of `Edge` or `HAlign`, and a change of
 * the work areas or the monitors. Nothing here runs on a timer, so a
 * border resize by the user stands until one of those events.
 *
 * The Shell's objects (`global.display`, `Main.layoutManager`, and the
 * windows) are injected. `extension.js` is the only file that hands the
 * real ones in, so node can run this module over plain objects.
 */
export class WindowManager {
    #display;
    #layoutManager;
    #app;
    #log;
    /** Every window listened to, with its signal ids and whether it is managed. */
    #tracked = new Map();
    /** The Shell-wide signals, as [emitter, signal id] pairs. */
    #shellHandlers = [];
    #unsubscribe;

    /**
     * @param {{ display: object, layoutManager: object }} shell
     *   `display` lists the windows, names the primary monitor, and signals
     *   `window-created` and `workareas-changed`. `layoutManager` answers the
     *   work area of a monitor and signals `monitors-changed`.
     * @param {import('./app.js').DropTermApp} app
     * @param {{ info(message: string): void }} log
     */
    constructor({ display, layoutManager }, app, log) {
        this.#display = display;
        this.#layoutManager = layoutManager;
        this.#app = app;
        this.#log = log;
        this.#unsubscribe = app.onChange((change) => {
            if (change.placement) {
                this.#placeAll();
            }
            if (change.pids) {
                this.checkAll();
            }
        });
        this.#shellHandlers.push([
            display,
            display.connect('workareas-changed', () => this.#placeAll()),
        ]);
        this.#shellHandlers.push([
            layoutManager,
            layoutManager.connect('monitors-changed', () => this.#placeAll()),
        ]);
    }

    /** Runs the match rule over every window that exists. Called at enable. */
    checkAll() {
        for (const window of this.#display.list_all_windows()) {
            this.check(window);
        }
    }

    /**
     * Runs the match rule over one new window. The title and the class
     * arrive after `window-created`, so a window that fails now is
     * listened to and checked again when either lands.
     *
     * @param {object} window
     */
    check(window) {
        const entry = this.#listen(window);
        if (entry.managed) {
            return;
        }
        if (!isTerminalWindow(window, this.#app.pids(), this.#app.contract)) {
            return;
        }
        entry.managed = true;
        entry.signalIds.push(window.connect('shown', () => this.#shape(window)));
        this.#log.info('dropterm extension: managing a DropTerm terminal window');
        this.#shape(window);
    }

    /** The `window-created` handler. */
    onWindowCreated(window) {
        this.check(window);
    }

    /**
     * Restores every managed window to an ordinary one and disconnects
     * every signal. Called at disable. Nothing calls a window at
     * `unmanaged`: by then the window is gone.
     */
    destroy() {
        this.#unsubscribe();
        for (const [emitter, signalId] of this.#shellHandlers) {
            emitter.disconnect(signalId);
        }
        this.#shellHandlers = [];
        for (const [window, entry] of this.#tracked) {
            if (entry.managed) {
                this.#restore(window);
            }
            for (const signalId of entry.signalIds) {
                window.disconnect(signalId);
            }
        }
        this.#tracked.clear();
    }

    #listen(window) {
        const existing = this.#tracked.get(window);
        if (existing) {
            return existing;
        }
        const entry = { signalIds: [], managed: false };
        const recheck = () => this.check(window);
        entry.signalIds.push(
            window.connect('notify::title', recheck),
            window.connect('notify::wm-class', recheck),
            window.connect('unmanaged', () => this.#forget(window)),
        );
        this.#tracked.set(window, entry);
        return entry;
    }

    #forget(window) {
        const entry = this.#tracked.get(window);
        if (!entry) {
            return;
        }
        for (const signalId of entry.signalIds) {
            window.disconnect(signalId);
        }
        this.#tracked.delete(window);
    }

    #restore(window) {
        if (window.above) {
            window.unmake_above();
        }
        window.unstick();
    }

    #placeAll() {
        for (const [window, entry] of this.#tracked) {
            if (entry.managed) {
                this.#place(window);
            }
        }
    }

    /**
     * Gives a window the drop-down's shape: placed, raised, and stuck.
     * A window the Shell is not showing is left alone altogether; the
     * `shown` handler gives it the whole shape right after the
     * compositor has shown it, which is also when ddterm raises and
     * sticks its window (`wm.js`).
     */
    #shape(window) {
        if (window.is_hidden()) {
            return;
        }
        this.#place(window);
        // `make_above` raises the window, and so does `unmake_above`, so
        // the flag is read before either is called (ddterm's wm.js).
        if (!window.above) {
            window.make_above();
        }
        window.stick();
    }

    #place(window) {
        // Never a window the Shell is not showing. The compositor places
        // it by its own rule when it next shows it, and `shown` applies
        // this placement right after that; a move made now is the one
        // that placement replaces.
        if (window.is_hidden()) {
            return;
        }
        const primary = this.#display.get_primary_monitor();
        const workArea = this.#layoutManager.getWorkAreaForMonitor(primary);
        // No work area means the monitors are being reconfigured; the
        // change that ends it applies the placement again.
        if (!workArea) {
            return;
        }
        const frame = window.get_frame_rect();
        if (window.get_monitor() !== primary) {
            window.move_to_monitor(primary);
        }
        const target = targetRect({
            workArea,
            size: { width: frame.width, height: frame.height },
            ...this.#app.placement(),
        });
        window.move_frame(true, target.x, target.y);
        // The window keeps its own size unless it does not fit; only
        // then does a resize carry the clamped size.
        if (target.width !== frame.width || target.height !== frame.height) {
            window.move_resize_frame(false, target.x, target.y, target.width, target.height);
        }
    }
}
