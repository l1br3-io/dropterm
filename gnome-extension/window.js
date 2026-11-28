import { targetRect } from './geometry.js';
import { DURATION_MS, offset, reverse, shouldSlide, start, translation } from './slide.js';

/**
 * How long the Shell's flattened close transitions outlast the slide,
 * in milliseconds: two frames at 60 Hz. The Shell destroys the window's
 * actor when they end, and the slide's last frame has to be painted
 * before that, whatever order the compositor advances two timelines
 * that share a frame in.
 */
const HIDE_LINGER_MS = 34;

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
 * The same window slides. The compositor animates every window it maps
 * and destroys, and it tells the Shell through `map` and `destroy`
 * signals before its own transitions start. On a managed window's
 * `map`, this controller replaces GNOME's start pose (a tiny scale and
 * no opacity) with the resting one, stands the window a full height
 * beyond its edge, and plays the slide in on a timeline of its own; the
 * Shell's transitions then run flat and still carry its completion.
 * On `destroy` the Shell's own fade and shrink are flattened the same
 * way, and the frozen actor slides out; a hide that lands while the
 * show slide runs turns the window back from where it stood. That
 * slide outlives its window: the compositor announces the unmanaging,
 * the effect, and the `unmanaged` from one call, while the actor lives
 * on until the effect completes. The window itself never moves or
 * resizes: only its image is translated, and kept inside its monitor
 * while it travels.
 *
 * With the slide toggle off the window gets none of the GNOME effect
 * either: the toggle means instant, as it does where the app draws the
 * slide itself.
 *
 * The Shell's objects (`global.display`, `Main.layoutManager`, the
 * windows, and the slide's own collaborators) are injected.
 * `extension.js` is the only file that hands the real ones in, so node
 * can run this module over plain objects.
 */
export class WindowManager {
    #display;
    #layoutManager;
    #app;
    #log;
    /** Every window listened to, with its signal ids and whether it is managed. */
    #tracked = new Map();
    /** The Shell as the slide needs it: the window manager's signals, the two settings, the timeline, the clip. */
    #slide;
    /** The managed windows already unmanaged whose hide slide still runs. */
    #leaving = new Set();
    /** The Shell-wide signals, as [emitter, signal id] pairs. */
    #shellHandlers = [];
    #unsubscribe;

    /**
     * @param {{ display: object, layoutManager: object, slide: object }} shell
     *   `display` lists the windows, names the primary monitor, and signals
     *   `window-created` and `workareas-changed`. `layoutManager` answers the
     *   work area of a monitor and signals `monitors-changed`. `slide` is the
     *   Shell as the slide needs it: `windowManager` (the compositor's `map`
     *   and `destroy` signals, each handing the window's actor, and
     *   `kill-window-effects`, when the Shell takes them back),
     *   `animationsEnabled()` and `overviewVisible()` (the Shell's own
     *   conditions for animating a window), `monitorRect(window)` (the
     *   window's monitor in stage coordinates, or null), `play(actor,
     *   durationMs, { frame, done })` (a timeline on the actor that hands
     *   each frame its elapsed milliseconds, answering `{ stop() }`), and
     *   `clip(actor, rectOrNull)`.
     * @param {import('./app.js').DropTermApp} app
     * @param {{ info(message: string): void }} log
     */
    constructor({ display, layoutManager, slide }, app, log) {
        this.#display = display;
        this.#layoutManager = layoutManager;
        this.#slide = slide;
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
        this.#shellHandlers.push([
            slide.windowManager,
            slide.windowManager.connect('map', (_shellWm, actor) => this.#onMap(actor)),
        ]);
        this.#shellHandlers.push([
            slide.windowManager,
            slide.windowManager.connect('destroy', (_shellWm, actor) => this.#onDestroy(actor)),
        ]);
        this.#shellHandlers.push([
            slide.windowManager,
            slide.windowManager.connect('kill-window-effects', (_shellWm, actor) =>
                this.#onEffectsKilled(actor),
            ),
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
        // The compositor's own object for the window: what the `map` and
        // `destroy` signals hand over, and what the slide moves.
        entry.actor = window.get_compositor_private();
        entry.signalIds.push(window.connect('shown', () => this.#shape(window)));
        entry.signalIds.push(
            window.connect('notify::mapped', () => {
                if (window.mapped) {
                    this.#skipIfOff(entry);
                }
            }),
            window.connect('unmanaging', () => this.#skipIfOff(entry)),
        );
        this.#log.info('dropterm extension: managing a DropTerm terminal window');
        this.#shape(window);
    }

    /** The `window-created` handler. */
    onWindowCreated(window) {
        this.check(window);
    }

    /**
     * Restores every managed window to an ordinary one, stops every
     * live slide, and disconnects every signal. Called at disable. A
     * window still shown must not stay translated behind a disabled
     * extension, so a show slide in progress leaves it at rest.
     * Nothing calls a window at `unmanaged`: by then the window is
     * gone, and only its actor, still sliding out, is remembered here.
     */
    destroy() {
        this.#unsubscribe();
        for (const [emitter, signalId] of this.#shellHandlers) {
            emitter.disconnect(signalId);
        }
        this.#shellHandlers = [];
        for (const entry of this.#leaving) {
            this.#stopSlide(entry);
        }
        for (const [window, entry] of this.#tracked) {
            this.#stopSlide(entry, true);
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
        const entry = { signalIds: [], managed: false, actor: null, slide: null };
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
        // The compositor announces `unmanaged` from the same call that
        // started the hide slide, and the actor lives on until that
        // slide's effect completes. The slide is kept, and set aside,
        // so that `destroy()` still finds it.
        if (entry.slide?.slide.direction === 'Out') {
            this.#leaving.add(entry);
        } else {
            this.#stopSlide(entry);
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

    /** The managed window whose compositor actor is `actor`, or none. */
    #managedByActor(actor) {
        for (const [window, entry] of this.#tracked) {
            if (entry.managed && entry.actor === actor) {
                return { window, entry };
            }
        }
        return null;
    }

    /** Whether a managed window's effect gives way to the slide. */
    #slideWanted() {
        return shouldSlide({
            slideAnimation: this.#app.slideAnimation(),
            animationsEnabled: this.#slide.animationsEnabled(),
            overviewVisible: this.#slide.overviewVisible(),
        });
    }

    /**
     * Asks the Shell to play none of its effect for a managed window
     * whose toggle is off. The ask is taken at the two moments that
     * precede the effects, the window mapping and its unmanaging. With
     * the toggle on nothing is skipped: the slide replaces the effect.
     */
    #skipIfOff(entry) {
        // A window without a compositor actor has no effect to skip.
        if (this.#app.slideAnimation() || !entry.actor) {
            return;
        }
        this.#slide.skipEffect(entry.actor);
    }

    /**
     * The compositor's `map` of a window's actor. It has already set
     * GNOME's start pose and shown the actor, and its own transitions
     * start only once this signal's handlers have returned, from
     * whatever the actor reads then. So the resting pose written here
     * is what they animate from and to: they run flat, and the Shell's
     * completion still fires at their end. This runs before the
     * compositor's `shown`, which places the window: the translation
     * is relative to the actor, and the clip waits for the first frame.
     */
    #onMap(actor) {
        const managed = this.#managedByActor(actor);
        if (!managed || !this.#slideWanted()) {
            return;
        }
        const { window, entry } = managed;
        const edge = this.#app.placement().edge;
        this.#stopSlide(entry);
        entry.slide = this.#playSlide(entry, start('In', window.get_frame_rect().height), edge);
        this.#log.info(`dropterm extension: sliding a DropTerm terminal window in (${edge})`);
    }

    /**
     * Plays `slide` on the managed window's actor. A slide in first
     * puts the actor at the resting scale and opacity, since GNOME's
     * effect starts from a tiny, transparent one. Each frame writes the
     * eased translation and the monitor's clip around it, because the
     * compositor clips a window to nothing and a monitor stacked beyond
     * the edge would otherwise show the drawer arriving. The live slide
     * is returned with its last elapsed time, which is where a
     * reversal starts from. `monitor` is the window's monitor's rect
     * when the caller could read it; otherwise the first frame reads
     * it, by which time the window has been placed.
     */
    #playSlide(entry, slide, edge, monitor = null) {
        const { actor } = entry;
        const showing = slide.direction === 'In';
        if (showing) {
            actor.scale_x = 1;
            actor.scale_y = 1;
            actor.opacity = 255;
            actor.translation_x = 0;
        }
        actor.translation_y = translation(edge, offset(slide, 0));
        const live = { slide, elapsed: 0, stopped: false, handle: null, onDestroy: 0, monitor };
        live.handle = this.#slide.play(actor, DURATION_MS, {
            frame: (elapsedMs) => {
                if (live.stopped) {
                    return;
                }
                live.elapsed = elapsedMs;
                const translationY = translation(edge, offset(slide, elapsedMs));
                actor.translation_y = translationY;
                // No rect yet means none could be read (the monitors
                // being reconfigured), so it is tried again.
                live.monitor ??= this.#slide.monitorRect(entry.window);
                this.#clipToMonitor(entry, live.monitor, translationY);
            },
            done: () => {
                if (live.stopped) {
                    return;
                }
                this.#stopSlide(entry);
                // The endpoint is written here too: the last frame can
                // arrive a few milliseconds short of the duration.
                actor.translation_y = translation(edge, offset(slide, DURATION_MS));
                if (showing) {
                    this.#slide.clip(actor, null);
                }
            },
        });
        // The Shell destroys the actor once its effect completes, or
        // when an effect is skipped: the slide must not outlive it.
        live.onDestroy = actor.connect('destroy', () => this.#stopSlide(entry));
        return live;
    }

    /**
     * The compositor's `destroy` of a managed window's actor. The
     * Shell has started its own close effect, a fade and a shrink, and
     * hangs that effect's completion (which destroys the actor) on the
     * first transition it created. Flattened, the transitions keep the
     * completion and lose the motion. The actor is frozen from here
     * and keeps its last frame, which is the image that slides out.
     *
     * When the map effect was still running, the compositor has
     * already killed it, and the Shell's completion of it has reset
     * the translation: a reversal therefore reads the show slide's own
     * clock, never the actor.
     */
    #onDestroy(actor) {
        // Nothing below reads the actor before this return. With
        // GNOME's animations off, the Shell completes its effect inside
        // its own handler, and the compositor then destroys the actor
        // as soon as this signal's handlers return: there is nothing
        // left to slide.
        const managed = this.#managedByActor(actor);
        if (!managed || !this.#slideWanted()) {
            return;
        }
        const { window, entry } = managed;
        for (const [name, flat] of [
            ['opacity', 255],
            ['scale-x', 1],
            ['scale-y', 1],
        ]) {
            const stock = actor.get_transition(name);
            if (stock) {
                stock.set_from(flat);
                stock.set_to(flat);
                // The Shell destroys the actor when these end. They are
                // kept longer than the slide, so its last frame is always
                // painted before the actor goes.
                stock.duration = DURATION_MS + HIDE_LINGER_MS;
            }
        }
        const showing = entry.slide;
        const distance = window.get_frame_rect().height;
        const slide = showing ? reverse(showing.slide, showing.elapsed) : start('Out', distance);
        // The monitor is read now: the compositor clears it from the
        // window before this call returns, and every frame of the
        // slide comes after that.
        const monitor = this.#slide.monitorRect(window);
        this.#stopSlide(entry);
        entry.slide = this.#playSlide(entry, slide, this.#app.placement().edge, monitor);
        this.#log.info(
            `dropterm extension: sliding a DropTerm terminal window out (${this.#app.placement().edge})`,
        );
    }

    /**
     * Keeps a managed window's image inside its monitor. The clip is
     * written in the actor's own coordinates, and it sits inside the
     * actor's transform, so it travels with the translation unless it
     * is moved back by it: that is why every frame writes it anew.
     */
    #clipToMonitor(entry, monitor, translationY) {
        if (!monitor) {
            return;
        }
        const { actor } = entry;
        this.#slide.clip(actor, {
            x: monitor.x - actor.x - actor.translation_x,
            y: monitor.y - actor.y - translationY,
            width: monitor.width,
            height: monitor.height,
        });
    }

    /**
     * The Shell taking a window's effects back. It does so when it
     * minimizes or resizes the window mid-effect, and it resets the
     * translation itself before animating the actor its own way. The
     * slide steps aside at once, leaving a shown window at rest, or the
     * two would write the translation in turns.
     */
    #onEffectsKilled(actor) {
        const managed = this.#managedByActor(actor);
        if (managed) {
            this.#stopSlide(managed.entry, true);
        }
    }

    /**
     * Stops a managed window's live slide, if it has one, and forgets
     * it. The actor is left as it stands, unless `rest` is set and a
     * show slide was cut short: the window is then still shown, and
     * would stay translated beyond its edge.
     */
    #stopSlide(entry, rest = false) {
        const live = entry.slide;
        if (!live) {
            return;
        }
        entry.slide = null;
        this.#leaving.delete(entry);
        live.stopped = true;
        live.handle.stop();
        entry.actor.disconnect(live.onDestroy);
        if (rest && live.slide.direction === 'In') {
            entry.actor.translation_y = 0;
            this.#slide.clip(entry.actor, null);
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
