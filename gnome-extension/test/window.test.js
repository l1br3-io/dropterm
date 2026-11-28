import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CONTRACT } from '../contract.js';
import { DURATION_MS, offset, start } from '../slide.js';
import { isTerminalWindow, WindowManager } from '../window.js';

const PID = 4242;
const WORK_AREA = { x: 0, y: 27, width: 1920, height: 1053 };
const RECT = { x: 100, y: 500, width: 960, height: 400 };

/** An object with `connect`, `disconnect`, and a test-side `emit`. */
function emitter(methods) {
    const handlers = new Map();
    let nextId = 1;
    const self = {
        ...methods,
        connect(signal, callback) {
            const id = nextId++;
            handlers.set(id, { signal, callback });
            return id;
        },
        disconnect(id) {
            handlers.delete(id);
        },
        /** Runs the handlers of one signal, as GLib does: the emitter first, then the arguments. */
        emit(signal, ...args) {
            for (const { signal: on, callback } of [...handlers.values()]) {
                if (on === signal) {
                    callback(self, ...args);
                }
            }
        },
        handlerCount() {
            return handlers.size;
        },
    };
    return self;
}

/** Where the compositor's own rule puts a window the first time: the middle of the work area. */
const ITS_OWN_PLACEMENT = { x: 480, y: 353, width: 960, height: 400 };

/** The primary monitor, in stage coordinates: the work area plus the top bar. */
const MONITOR = { x: 0, y: 0, width: 1920, height: 1080 };

/**
 * A plain-object stand-in for the window's `Meta.WindowActor`: the
 * properties the slide writes, and the stock transitions the hide
 * flattens (none until a test puts them there).
 */
function fakeActor() {
    return emitter({
        scale_x: 1,
        scale_y: 1,
        opacity: 255,
        translation_x: 0,
        translation_y: 0,
        x: 0,
        y: 0,
        width: 960,
        height: 400,
        transitions: new Map(),
        get_transition(name) {
            return this.transitions.get(name) ?? null;
        },
    });
}

/** A stand-in for a stock transition the Shell left on an actor. */
function fakeTransition(from, to, durationMs = 150) {
    return {
        from,
        to,
        duration: durationMs,
        set_from(value) {
            this.from = value;
        },
        set_to(value) {
            this.to = value;
        },
    };
}

/**
 * A stand-in for the Shell objects the slide runs on: the window
 * manager (which emits the compositor's `map` and `destroy`), the two
 * settings, and the timeline and clip appliers the entry file builds.
 * Every timeline and every clip is recorded, so a test can drive the
 * frames by hand and read what was written.
 */
function fakeSlideShell({
    animationsEnabled = true,
    overviewVisible = false,
    monitor = MONITOR,
} = {}) {
    const windowManager = emitter({});
    const state = { animationsEnabled, overviewVisible, monitor };
    const timelines = [];
    const clips = [];
    const skipped = [];
    return {
        windowManager,
        timelines,
        clips,
        skipped,
        animationsEnabled: () => state.animationsEnabled,
        overviewVisible: () => state.overviewVisible,
        skipEffect: (actor) => skipped.push(actor),
        // The compositor clears a window's monitor inside the call that unmanages it.
        monitorRect: (window) => (window?.gone ? null : state.monitor),
        set(what) {
            Object.assign(state, what);
        },
        play(actor, durationMs, { frame, done }) {
            const timeline = { actor, durationMs, frame, done, stopped: false };
            timelines.push(timeline);
            return {
                stop: () => {
                    timeline.stopped = true;
                },
            };
        },
        clip: (actor, rect) => clips.push([actor, rect]),
    };
}

/** The compositor shows a window the first time, through to its map effect. */
function mutterMaps(window, slide) {
    window.mapped = true;
    window.emit('notify::mapped');
    window.frame = { ...ITS_OWN_PLACEMENT };
    Object.assign(window.actor, ITS_OWN_PLACEMENT);
    window.hidden = false;
    slide.windowManager.emit('map', window.actor);
    window.emit('shown');
}

/**
 * A plain-object stand-in for a `Meta.Window` that records every call
 * and, like the compositor, keeps the position it was last moved to.
 *
 * `hidden` is false unless said: a window the Shell is already
 * showing, as when the extension is switched on over a shown terminal,
 * or a match that arrives late. A window just created is hidden until
 * the compositor shows it (`mutterShows`).
 */
function fakeWindow({
    wmClass,
    pid,
    title,
    monitor = 0,
    rect = RECT,
    hidden = false,
    above = false,
    actor = fakeActor(),
}) {
    const window = emitter({
        calls: [],
        hidden,
        above,
        frame: rect,
        mapped: false,
        actor,
        get_compositor_private: () => actor,
        get_wm_class: () => wmClass,
        get_pid: () => pid,
        get_title: () => title,
        get_monitor: () => monitor,
        get_frame_rect: () => window.frame,
        is_hidden: () => window.hidden,
        move_to_monitor: (to) => {
            window.calls.push(['move_to_monitor', to]);
            monitor = to;
        },
        // A move or a resize syncs the window's actor at once, as the
        // compositor does (`meta_compositor_sync_window_geometry`).
        move_frame: (userOp, x, y) => {
            window.calls.push(['move_frame', userOp, x, y]);
            window.frame = { ...window.frame, x, y };
            if (actor) {
                Object.assign(actor, { x, y });
            }
        },
        move_resize_frame: (userOp, x, y, width, height) => {
            window.calls.push(['move_resize_frame', userOp, x, y, width, height]);
            window.frame = { x, y, width, height };
            if (actor) {
                Object.assign(actor, { x, y, width, height });
            }
        },
        make_above: () => {
            window.calls.push(['make_above']);
            window.above = true;
        },
        unmake_above: () => {
            window.calls.push(['unmake_above']);
            window.above = false;
        },
        stick: () => window.calls.push(['stick']),
        unstick: () => window.calls.push(['unstick']),
    });
    return window;
}

/** A terminal window: DropTerm's class, pid, and title. */
function terminalWindow(options = {}) {
    return fakeWindow({
        wmClass: CONTRACT.appId,
        pid: PID,
        title: CONTRACT.terminalTitle,
        ...options,
    });
}

function fakeApp({ pids = [PID], slideAnimation = true } = {}) {
    const listeners = new Set();
    let placement = { edge: 'Top', hAlign: 'Center' };
    let sliding = slideAnimation;
    let owned = [...pids];
    return {
        contract: CONTRACT,
        pids: () => new Set(owned),
        placement: () => placement,
        slideAnimation: () => sliding,
        /** DropTerm served the slide toggle. */
        setSlideAnimation(value) {
            sliding = value;
            for (const callback of listeners) callback({ slide: true });
        },
        onChange(callback) {
            listeners.add(callback);
            return () => listeners.delete(callback);
        },
        /** DropTerm served a new placement. */
        setPlacement(next) {
            placement = next;
            for (const callback of listeners) callback({ placement: true });
        },
        /** A bus name gained or lost an owner. */
        setPids(next) {
            owned = [...next];
            for (const callback of listeners) callback({ pids: true });
        },
    };
}

function fakeLog() {
    return {
        lines: [],
        info(message) {
            this.lines.push(message);
        },
    };
}

/**
 * A manager over one terminal window. `windows` lists other windows
 * beside it; `pids` replaces the pids behind DropTerm's bus names;
 * `slide` is `fakeSlideShell`'s argument.
 */
function setup(windowOptions = {}, { windows = [], pids, slide: slideOptions } = {}) {
    const window = terminalWindow(windowOptions);
    const display = emitter({
        list_all_windows: () => [...windows, window],
        get_primary_monitor: () => 0,
    });
    const layoutManager = emitter({ getWorkAreaForMonitor: () => WORK_AREA });
    const app = fakeApp({ pids });
    const log = fakeLog();
    const slide = fakeSlideShell(slideOptions);
    const manager = new WindowManager({ display, layoutManager, slide }, app, log);
    return { manager, window, display, layoutManager, app, log, slide };
}

/** How many times a window was told to move. */
const moves = (window) => window.calls.filter(([call]) => call === 'move_frame').length;

/**
 * The first show of a window, in the compositor's order (mutter 48.7,
 * `src/core/window.c`): `implement_showing` maps the window, which
 * emits `notify::mapped`, and then calls `meta_window_show`, which
 * places a window it has not placed yet, replacing whatever position
 * the window had, and emits `shown` at its end.
 */
function mutterShows(window) {
    window.mapped = true;
    window.emit('notify::mapped');
    window.frame = { ...ITS_OWN_PLACEMENT };
    window.hidden = false;
    window.emit('shown');
}

// --- the match rule ---

test('a window with a DropTerm app id, a DropTerm pid, and the title DropTerm is the terminal', () => {
    const pids = new Set([PID]);
    for (const wmClass of [CONTRACT.appId, CONTRACT.devAppId]) {
        const window = fakeWindow({ wmClass, pid: PID, title: 'DropTerm' });
        assert.equal(isTerminalWindow(window, pids, CONTRACT), true, wmClass);
    }
});

test('a DropTerm window under another title is refused: Settings, and an untitled window', () => {
    const pids = new Set([PID]);
    for (const title of ['Settings - DropTerm', null, 'dropterm', '']) {
        const window = terminalWindow({ title });
        assert.equal(isTerminalWindow(window, pids, CONTRACT), false, String(title));
    }
});

test('a window of another process is refused, whatever it calls itself', () => {
    const window = terminalWindow({ pid: PID + 1 });
    assert.equal(isTerminalWindow(window, new Set([PID]), CONTRACT), false);
});

test('a window of another class is refused, whoever owns it', () => {
    const pids = new Set([PID]);
    for (const wmClass of ['org.gnome.Nautilus', 'io.github.l1br3_io.dropterm.Other', null, '']) {
        const window = terminalWindow({ wmClass });
        assert.equal(isTerminalWindow(window, pids, CONTRACT), false, String(wmClass));
    }
});

test('the client type is never consulted', () => {
    const window = terminalWindow();
    window.get_client_type = () => {
        throw new Error('the client type was consulted');
    };

    assert.equal(isTerminalWindow(window, new Set([PID]), CONTRACT), true);
});

// --- the managed window ---

test('a matched window is, in order, moved to the primary monitor, placed, raised, and stuck', () => {
    const { manager, window } = setup({ monitor: 1 });

    manager.onWindowCreated(window);

    assert.deepEqual(window.calls, [
        ['move_to_monitor', 0],
        ['move_frame', true, 480, 27],
        ['make_above'],
        ['stick'],
    ]);
});

test('a window already on the primary monitor is not moved to it', () => {
    const { manager, window } = setup();

    manager.onWindowCreated(window);

    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['make_above'], ['stick']]);
});

test('a window too large for the work area is placed, then resized to fit, and only then', () => {
    const { manager, window } = setup({ rect: { x: 0, y: 0, width: 3000, height: 400 } });

    manager.onWindowCreated(window);

    assert.deepEqual(window.calls, [
        ['move_frame', true, 0, 27],
        ['move_resize_frame', false, 0, 27, 1920, 400],
        ['make_above'],
        ['stick'],
    ]);
});

test('a window that is already above other windows is not raised again, and is still stuck', () => {
    const { manager, window } = setup({ above: true });

    manager.onWindowCreated(window);

    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['stick']]);
});

test('the placement DropTerm serves decides the edge and the alignment', () => {
    const { manager, window, app } = setup();
    app.setPlacement({ edge: 'Bottom', hAlign: 'Right' });

    manager.onWindowCreated(window);

    assert.deepEqual(window.calls, [['move_frame', true, 960, 680], ['make_above'], ['stick']]);
});

test('the match is said in the log once', () => {
    const { manager, window, log } = setup();
    manager.onWindowCreated(window);
    manager.checkAll();

    assert.equal(log.lines.length, 1);
    assert.match(log.lines[0], /managing a DropTerm terminal window/);
});

// --- windows that are matched late ---

test('a window whose title arrives late is matched on that notify, and not before', () => {
    const { manager, window } = setup({ title: null });

    manager.onWindowCreated(window);
    assert.deepEqual(window.calls, []);

    window.get_title = () => 'DropTerm';
    window.emit('notify::title');

    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['make_above'], ['stick']]);
});

test('a window whose class arrives late is matched on that notify, and not before', () => {
    const { manager, window } = setup({ wmClass: null });

    manager.onWindowCreated(window);
    assert.deepEqual(window.calls, []);

    window.get_wm_class = () => CONTRACT.appId;
    window.emit('notify::wm-class');

    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['make_above'], ['stick']]);
});

test('a window is matched once the pid behind its bus name is known', () => {
    const { manager, window, app } = setup({}, { pids: [] });

    manager.onWindowCreated(window);
    assert.deepEqual(window.calls, []);

    app.setPids([PID]);

    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['make_above'], ['stick']]);
});

test('a window the rule refuses is left alone, to this day and at every later check', () => {
    const other = fakeWindow({ wmClass: 'org.gnome.Nautilus', pid: 7, title: 'Home' });
    const { manager, app } = setup({}, { windows: [other] });
    manager.onWindowCreated(other);
    manager.checkAll();
    app.setPids([PID, 7]);
    other.emit('notify::title');
    other.emit('notify::wm-class');

    assert.deepEqual(other.calls, []);
});

test('at enable, every window that exists is checked', () => {
    const other = fakeWindow({ wmClass: 'org.gnome.Nautilus', pid: 7, title: 'Home' });
    const { manager, window } = setup({}, { windows: [other] });

    manager.checkAll();

    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['make_above'], ['stick']]);
    assert.deepEqual(other.calls, []);
});

// --- the placement applied again ---

test('a window shown again, after the Shell hid it, is placed again', () => {
    const { manager, window } = setup();
    manager.onWindowCreated(window);
    const before = window.calls.length;

    // Minimized, or left behind on another workspace. The compositor
    // clears `hidden` before it emits `shown`. Raised already, so not
    // raised again; `stick` is a no-op in the compositor the second time.
    window.hidden = true;
    window.hidden = false;
    window.emit('shown');

    assert.deepEqual(window.calls.slice(before), [['move_frame', true, 480, 27], ['stick']]);
});

// --- a window not on screen yet ---

test('the first show lands at the edge, though the compositor places the window itself first', () => {
    // A window as `window-created` shows it: hidden, and without a size.
    const { manager, window } = setup({ hidden: true, rect: { x: 0, y: 0, width: 0, height: 0 } });
    manager.onWindowCreated(window);
    assert.deepEqual(window.calls, []);

    mutterShows(window);

    assert.deepEqual(window.frame, { x: 480, y: 27, width: 960, height: 400 });
    assert.deepEqual(window.calls, [['move_frame', true, 480, 27], ['make_above'], ['stick']]);
});

test('a window that is not on screen is left alone, by everything, until the compositor shows it', () => {
    const { manager, window, display, layoutManager, app } = setup({ hidden: true });
    manager.onWindowCreated(window);

    app.setPlacement({ edge: 'Bottom', hAlign: 'Center' });
    display.emit('workareas-changed');
    layoutManager.emit('monitors-changed');
    assert.deepEqual(window.calls, []);

    mutterShows(window);
    assert.deepEqual(window.calls, [['move_frame', true, 480, 680], ['make_above'], ['stick']]);
    assert.deepEqual(window.frame, { x: 480, y: 680, width: 960, height: 400 });
});

test('the placement is applied again when the edge or the alignment changes', () => {
    const { manager, window, app } = setup();
    manager.onWindowCreated(window);
    const before = window.calls.length;

    app.setPlacement({ edge: 'Bottom', hAlign: 'Left' });

    assert.deepEqual(window.calls.slice(before), [['move_frame', true, 0, 680]]);
});

test('the placement is applied again when the work areas change', () => {
    const { manager, window, display } = setup();
    manager.onWindowCreated(window);
    const before = window.calls.length;

    display.emit('workareas-changed');

    assert.deepEqual(window.calls.slice(before), [['move_frame', true, 480, 27]]);
});

test('the placement is applied again when the monitors change', () => {
    const { manager, window, layoutManager } = setup();
    manager.onWindowCreated(window);
    const before = window.calls.length;

    layoutManager.emit('monitors-changed');

    assert.deepEqual(window.calls.slice(before), [['move_frame', true, 480, 27]]);
});

test('nothing else applies the placement again, so a resize by the user stands', () => {
    const { manager, window, app } = setup();
    manager.onWindowCreated(window);

    window.emit('notify::title');
    window.emit('notify::wm-class');
    app.setPids([PID, 99]);
    manager.checkAll();

    assert.equal(moves(window), 1);
});

test('while the monitors are being reconfigured there is no work area, and nothing is placed', () => {
    const { window, layoutManager } = setup();
    layoutManager.getWorkAreaForMonitor = () => null;
    const before = window.calls.length;

    layoutManager.emit('monitors-changed');

    assert.equal(window.calls.length, before);
});

// --- the show slide ---

test('a managed window is put at rest and translated out when the compositor maps it', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);

    mutterMaps(window, slide);

    // Before any frame: GNOME's own start pose (a tiny scale, no
    // opacity) is replaced by the resting one, and the window stands a
    // full height above the edge.
    assert.equal(window.actor.scale_x, 1);
    assert.equal(window.actor.scale_y, 1);
    assert.equal(window.actor.opacity, 255);
    assert.equal(window.actor.translation_x, 0);
    assert.equal(window.actor.translation_y, -400);
    assert.equal(slide.timelines.length, 1);
    assert.equal(slide.timelines[0].actor, window.actor);
    assert.equal(slide.timelines[0].durationMs, 150);
});

test('the frames carry the curve: hidden, an eighth of the way at the midpoint, then at rest', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    const timeline = slide.timelines[0];

    timeline.frame(0);
    assert.equal(window.actor.translation_y, -400);
    timeline.frame(75);
    assert.equal(window.actor.translation_y, -50);
    timeline.frame(150);
    assert.equal(window.actor.translation_y, 0);

    timeline.done();
    assert.equal(window.actor.translation_y, 0);
});

test('the actor is clipped to its monitor on every frame, and the edge stays put while the image travels', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    const timeline = slide.timelines[0];
    const monitor = { x: -480, y: -27, width: 1920, height: 1080 };
    // The clip lives inside the actor's own transform, so it would
    // travel with the image unless it is moved back by the translation.
    const clipAt = (translationY) => ({ ...monitor, y: monitor.y - translationY });

    // Nothing is written before the first frame.
    assert.deepEqual(slide.clips, []);
    timeline.frame(0);
    timeline.frame(75);
    timeline.frame(150);
    assert.deepEqual(slide.clips, [
        [window.actor, clipAt(-400)],
        [window.actor, clipAt(-50)],
        [window.actor, clipAt(0)],
    ]);

    timeline.done();
    assert.deepEqual(slide.clips.at(-1), [window.actor, null]);
});

test('with no monitor rect there is no clip, and the slide still plays', () => {
    const { manager, window, slide } = setup({}, { slide: { monitor: null } });
    manager.onWindowCreated(window);

    mutterMaps(window, slide);
    slide.timelines[0].frame(75);

    assert.equal(window.actor.translation_y, -50);
    assert.deepEqual(slide.clips, []);
});

test('the Bottom edge slides the window up from the bottom', () => {
    const { manager, window, slide, app } = setup();
    app.setPlacement({ edge: 'Bottom', hAlign: 'Center' });
    manager.onWindowCreated(window);

    mutterMaps(window, slide);

    assert.equal(window.actor.translation_y, 400);
    slide.timelines[0].frame(75);
    assert.equal(window.actor.translation_y, 50);
});

test('the slide does not play when DropTerm serves the toggle off', () => {
    const { manager, window, slide, app } = setup();
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);
    Object.assign(window.actor, { scale_x: 0.01, scale_y: 0.05, opacity: 0 });

    mutterMaps(window, slide);

    assert.equal(slide.timelines.length, 0);
    assert.equal(window.actor.translation_y, 0);
});

test('the slide does not play when GNOME has its animations off', () => {
    const { manager, window, slide } = setup({}, { slide: { animationsEnabled: false } });
    manager.onWindowCreated(window);
    Object.assign(window.actor, { scale_x: 0.01, scale_y: 0.05, opacity: 0 });

    mutterMaps(window, slide);

    assert.equal(slide.timelines.length, 0);
    // The actor still carries GNOME's own start pose: untouched.
    assert.equal(window.actor.scale_x, 0.01);
    assert.equal(window.actor.opacity, 0);
});

test('the slide does not play while the overview is showing', () => {
    const { manager, window, slide } = setup({}, { slide: { overviewVisible: true } });
    manager.onWindowCreated(window);

    mutterMaps(window, slide);

    assert.equal(slide.timelines.length, 0);
});

test('an actor that belongs to no managed window is left alone by a map', () => {
    const { slide } = setup();
    const other = fakeActor();
    Object.assign(other, { scale_x: 0.01, scale_y: 0.05, opacity: 0 });

    slide.windowManager.emit('map', other);

    assert.equal(slide.timelines.length, 0);
    assert.equal(other.translation_y, 0);
    assert.equal(other.scale_x, 0.01);
});

test('the map of a window that is not managed yet touches nothing', () => {
    const { manager, window, slide } = setup({ hidden: true, title: null });
    manager.onWindowCreated(window);

    window.mapped = true;
    window.emit('notify::mapped');
    slide.windowManager.emit('map', window.actor);

    assert.equal(slide.timelines.length, 0);
});

test('a second map while the slide runs stops the first timeline before the second starts', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    slide.windowManager.emit('map', window.actor);
    slide.windowManager.emit('map', window.actor);

    assert.equal(slide.timelines.length, 2);
    assert.equal(slide.timelines[0].stopped, true);
    assert.equal(slide.timelines[1].stopped, false);
});

test('the slide is said in the log once, with its direction and its edge', () => {
    const { manager, window, slide, log, app } = setup();
    app.setPlacement({ edge: 'Bottom' });
    manager.onWindowCreated(window);
    const before = log.lines.length;

    mutterMaps(window, slide);

    assert.equal(log.lines.length, before + 1);
    assert.match(log.lines.at(-1), /sliding a DropTerm terminal window in \(Bottom\)/);
});

// --- the hide slide ---

/** GNOME's own close effect, as the Shell leaves it on an actor at `destroy`. */
function stockDestroyEffect(actor) {
    actor.transitions.set('opacity', fakeTransition(255, 0));
    actor.transitions.set('scale-x', fakeTransition(1, 0.8));
    actor.transitions.set('scale-y', fakeTransition(1, 0.8));
}

test('at the destroy of a managed window, the Shell effect is flattened and the window slides out to its hidden translation', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);

    slide.windowManager.emit('destroy', window.actor);

    for (const name of ['opacity', 'scale-x', 'scale-y']) {
        const stock = window.actor.transitions.get(name);
        assert.deepEqual([stock.from, stock.to], name === 'opacity' ? [255, 255] : [1, 1], name);
        // The Shell destroys the actor when these end, so they are kept
        // a couple of frames longer than the slide.
        assert.ok(stock.duration > DURATION_MS, name);
    }
    // The window stands at rest when the slide-out begins.
    assert.equal(window.actor.translation_y, 0);
    const out = slide.timelines.at(-1);
    out.frame(75);
    assert.equal(window.actor.translation_y, -50);
    out.frame(150);
    assert.equal(window.actor.translation_y, -400);
});

test('the hide slide ends at the hidden translation even if its last frame came early', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);
    slide.windowManager.emit('destroy', window.actor);
    const out = slide.timelines.at(-1);

    out.frame(120);
    out.done();

    assert.equal(window.actor.translation_y, -400);
});

test('the hide slide leaves the clip on: the actor is on its way out', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].frame(0);
    slide.timelines[0].done();
    assert.deepEqual(slide.clips.at(-1), [window.actor, null]);
    const clipsAtRest = slide.clips.length;
    stockDestroyEffect(window.actor);

    slide.windowManager.emit('destroy', window.actor);
    const out = slide.timelines.at(-1);
    out.frame(0);
    out.frame(75);
    out.done();

    // Each frame holds the monitor's top edge in place, and the last
    // clip stays on: the actor is on its way out.
    assert.deepEqual(slide.clips.slice(clipsAtRest), [
        [window.actor, { x: -480, y: -27, width: 1920, height: 1080 }],
        [window.actor, { x: -480, y: 23, width: 1920, height: 1080 }],
    ]);
});

test('with no stock transition on the actor, the hide slide still plays', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();

    slide.windowManager.emit('destroy', window.actor);
    const out = slide.timelines.at(-1);
    out.frame(150);

    assert.equal(window.actor.translation_y, -400);
});

test('a hide 40 ms into the show slide turns the window back from exactly where it stood', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].frame(40);
    stockDestroyEffect(window.actor);

    slide.windowManager.emit('destroy', window.actor);

    const out = slide.timelines.at(-1);
    assert.equal(slide.timelines[0].stopped, true);
    // No pop to rest: the slide-out starts at the show slide's pose.
    assert.equal(window.actor.translation_y, -offset(start('In', 400), 40));
    out.frame(DURATION_MS);
    assert.equal(window.actor.translation_y, -400);
});

test('the toggle off leaves a destroyed window to the GNOME effect', () => {
    const { manager, window, slide, app } = setup();
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);
    stockDestroyEffect(window.actor);

    slide.windowManager.emit('destroy', window.actor);

    assert.equal(slide.timelines.length, 0);
    assert.deepEqual([window.actor.transitions.get('opacity').to], [0]);
    assert.equal(window.actor.translation_y, 0);
});

test('with GNOME animations off, a destroyed actor is not even read', () => {
    // The Shell completes its effect inside its own handler there, so
    // the actor is gone before an extension's handler runs.
    const dead = new Proxy(
        {},
        {
            get(_target, property) {
                throw new Error(`the destroyed actor was read: ${String(property)}`);
            },
            set(_target, property) {
                throw new Error(`the destroyed actor was written: ${String(property)}`);
            },
        },
    );
    // The window is not on screen yet, so nothing has had a reason to
    // touch its actor: what follows is the whole of its life.
    const { manager, window, slide } = setup(
        { actor: dead, hidden: true },
        { slide: { animationsEnabled: false } },
    );
    manager.onWindowCreated(window);

    slide.windowManager.emit('map', dead);
    slide.windowManager.emit('destroy', dead);

    assert.equal(slide.timelines.length, 0);
});

test('an actor that belongs to no managed window is left alone by a destroy', () => {
    const { slide } = setup();
    const other = fakeActor();
    stockDestroyEffect(other);

    slide.windowManager.emit('destroy', other);

    assert.equal(slide.timelines.length, 0);
    assert.equal(other.transitions.get('opacity').to, 0);
    assert.equal(other.translation_y, 0);
});

test('the hide slide is said in the log once, with its direction and its edge', () => {
    const { manager, window, slide, log, app } = setup();
    app.setPlacement({ edge: 'Bottom' });
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    const before = log.lines.length;

    slide.windowManager.emit('destroy', window.actor);

    assert.equal(log.lines.length, before + 1);
    assert.match(log.lines.at(-1), /sliding a DropTerm terminal window out \(Bottom\)/);
});

// --- off means instant ---

test('with the toggle off, the map of a managed window skips the GNOME effect', () => {
    const { manager, window, slide, app } = setup();
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);

    mutterMaps(window, slide);

    assert.deepEqual(slide.skipped, [window.actor]);
    assert.equal(slide.timelines.length, 0);
});

test('with the toggle off, a window about to be unmanaged skips the GNOME effect', () => {
    const { manager, window, slide, app } = setup();
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);

    window.emit('unmanaging');

    assert.deepEqual(slide.skipped, [window.actor]);
});

test('with the toggle on, no effect is skipped: the slide replaces it instead', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);

    window.emit('unmanaging');

    assert.deepEqual(slide.skipped, []);
});

test('a notify that says the window stopped being mapped skips nothing', () => {
    const { manager, window, slide, app } = setup();
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);

    window.mapped = false;
    window.emit('notify::mapped');

    assert.deepEqual(slide.skipped, []);
});

test('the two skip moments are listened to once a window is managed, and no longer', () => {
    const { manager, window, slide, app } = setup();
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);
    // Three listeners every listened-to window has (the title, the
    // class, `unmanaged`), and the match adds three of its own.
    assert.equal(window.handlerCount(), 6);

    window.emit('unmanaged');
    window.emit('unmanaging');
    window.emit('notify::mapped');

    assert.equal(window.handlerCount(), 0);
    assert.deepEqual(slide.skipped, []);
});

// --- the life cycle ---

test('disable during a show slide stops it and leaves the window at rest, with no clip', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].frame(40);

    manager.destroy();

    assert.equal(slide.timelines[0].stopped, true);
    assert.equal(window.actor.translation_y, 0);
    assert.deepEqual(slide.clips.at(-1), [window.actor, null]);
    assert.equal(slide.windowManager.handlerCount(), 0);

    slide.windowManager.emit('map', window.actor);
    slide.windowManager.emit('destroy', window.actor);
    assert.equal(slide.timelines.length, 1);
});

test('disable during a hide slide stops it and leaves the actor as it stands', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    slide.windowManager.emit('destroy', window.actor);
    const out = slide.timelines.at(-1);
    out.frame(75);
    const pose = window.actor.translation_y;
    const clips = slide.clips.length;

    manager.destroy();

    assert.equal(out.stopped, true);
    assert.equal(window.actor.translation_y, pose);
    assert.equal(slide.clips.length, clips);
});

test('a window unmanaged during a show slide has its slide stopped and its actor untouched', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].frame(40);
    const pose = window.actor.translation_y;
    const clips = slide.clips.length;

    window.emit('unmanaged');

    assert.equal(slide.timelines[0].stopped, true);
    assert.equal(window.actor.translation_y, pose);
    assert.equal(slide.clips.length, clips);
});

test('the actor own destroy stops a live slide, and nothing the timeline says afterwards reaches it', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].frame(40);
    const pose = window.actor.translation_y;
    const clips = slide.clips.length;

    window.actor.emit('destroy');
    // A late frame and a late completion, as a stopped timeline might still owe.
    slide.timelines[0].frame(120);
    slide.timelines[0].done();

    assert.equal(slide.timelines[0].stopped, true);
    assert.equal(window.actor.translation_y, pose);
    assert.equal(slide.clips.length, clips);
    assert.equal(window.actor.handlerCount(), 0);
});

test('a finished slide forgets the actor own destroy, and stopping again is harmless', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();

    assert.equal(window.actor.handlerCount(), 0);

    manager.destroy();
    assert.equal(slide.timelines[0].stopped, true);
});

// --- a hide in the compositor's order ---

/** One call of `meta_window_unmanage` (mutter 48.7): unmanaging, the destroy effect, unmanaged. */
function mutterUnmanages(window, slide) {
    window.emit('unmanaging');
    slide.windowManager.emit('destroy', window.actor);
    window.gone = true;
    window.emit('unmanaged');
}

test('in the compositor order, the hide slide outlives its window and runs to its end', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);

    mutterUnmanages(window, slide);
    const out = slide.timelines.at(-1);

    // The window is gone and its slide is not stopped with it.
    assert.equal(out.stopped, false);
    out.frame(75);
    assert.equal(window.actor.translation_y, -50);
    out.frame(150);
    out.done();
    assert.equal(window.actor.translation_y, -400);
});

test('the hide slide keeps the monitor it was given, though its window has none anymore', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);
    mutterUnmanages(window, slide);
    const out = slide.timelines.at(-1);
    const clipsAtStart = slide.clips.length;

    out.frame(75);

    assert.deepEqual(slide.clips.slice(clipsAtStart), [
        [window.actor, { x: -480, y: 23, width: 1920, height: 1080 }],
    ]);
});

test('disable still stops a hide slide whose window is already gone', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);

    mutterUnmanages(window, slide);
    const out = slide.timelines.at(-1);
    out.frame(75);

    manager.destroy();

    assert.equal(out.stopped, true);
});

test('the actor own destroy still ends a hide slide whose window is gone', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);

    mutterUnmanages(window, slide);
    const out = slide.timelines.at(-1);
    out.frame(75);
    window.actor.emit('destroy');
    const pose = window.actor.translation_y;

    out.frame(150);
    out.done();

    assert.equal(out.stopped, true);
    assert.equal(window.actor.translation_y, pose);
});

// --- the Shell taking its effects back ---

test('when the Shell kills the effects during a show slide, the slide stops and the window rests', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].frame(40);

    slide.windowManager.emit('kill-window-effects', window.actor);
    // A late frame, as a stopped timeline might still owe.
    slide.timelines[0].frame(80);

    assert.equal(slide.timelines[0].stopped, true);
    assert.equal(window.actor.translation_y, 0);
    assert.deepEqual(slide.clips.at(-1), [window.actor, null]);
});

test('when the Shell kills the effects during a hide slide, the slide stops and the actor stands', () => {
    const { manager, window, slide } = setup();
    manager.onWindowCreated(window);
    mutterMaps(window, slide);
    slide.timelines[0].done();
    stockDestroyEffect(window.actor);
    slide.windowManager.emit('destroy', window.actor);
    const out = slide.timelines.at(-1);
    out.frame(75);

    slide.windowManager.emit('kill-window-effects', window.actor);
    const pose = window.actor.translation_y;
    out.frame(150);

    assert.equal(out.stopped, true);
    assert.equal(window.actor.translation_y, pose);
});

// --- a window without an actor ---

test('a window without a compositor actor asks for no skip', () => {
    const { manager, window, slide, app } = setup({ actor: null });
    app.setSlideAnimation(false);
    manager.onWindowCreated(window);

    window.emit('unmanaging');

    assert.deepEqual(slide.skipped, []);
});

// --- leaving ---

test('an unmanaged window is forgotten with no call, and is never placed again', () => {
    const { manager, window, display } = setup();
    manager.onWindowCreated(window);
    const before = window.calls.length;

    window.emit('unmanaged');
    display.emit('workareas-changed');
    window.emit('notify::title');

    assert.equal(window.calls.length, before);
    assert.equal(window.handlerCount(), 0);
});

test('destroy restores every managed window: unraised only if raised, and unstuck', () => {
    const raised = terminalWindow();
    const plain = terminalWindow();
    const display = emitter({
        list_all_windows: () => [raised, plain],
        get_primary_monitor: () => 0,
    });
    const layoutManager = emitter({ getWorkAreaForMonitor: () => WORK_AREA });
    const manager = new WindowManager(
        { display, layoutManager, slide: fakeSlideShell() },
        fakeApp(),
        fakeLog(),
    );
    manager.checkAll();
    plain.above = false;

    manager.destroy();

    assert.deepEqual(raised.calls.slice(-2), [['unmake_above'], ['unstick']]);
    assert.deepEqual(plain.calls.slice(-1), [['unstick']]);
});

test('destroy leaves an ordinary window alone', () => {
    const other = fakeWindow({ wmClass: 'org.gnome.Nautilus', pid: 7, title: 'Home' });
    const { manager } = setup({}, { windows: [other] });
    manager.checkAll();
    manager.destroy();

    assert.deepEqual(other.calls, []);
    assert.equal(other.handlerCount(), 0);
});

test('destroy disconnects everything: no Shell signal and no DropTerm change reaches a window', () => {
    const { manager, window, display, layoutManager, app } = setup();
    manager.onWindowCreated(window);

    manager.destroy();
    const afterDestroy = window.calls.length;
    display.emit('workareas-changed');
    layoutManager.emit('monitors-changed');
    app.setPlacement({ edge: 'Bottom' });

    assert.deepEqual(window.calls.slice(-2), [['unmake_above'], ['unstick']]);
    assert.equal(window.calls.length, afterDestroy);
    assert.equal(window.handlerCount(), 0);
    assert.equal(display.handlerCount(), 0);
    assert.equal(layoutManager.handlerCount(), 0);
});
