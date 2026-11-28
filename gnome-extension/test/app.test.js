import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DropTermApp, decodeServed } from '../app.js';
import { CONTRACT } from '../contract.js';

const OWNER_A = ':1.42';
const OWNER_B = ':1.77';

/** A stand-in for the D-Bus object `extension.js` builds over Gio. */
function fakeBus() {
    const watchers = new Map();
    const pidQuestions = [];
    const watches = new Map();
    const bus = {
        /** Every watch and unwatch, in order: [what, bus name]. */
        log: [],
        watchName(busName, callbacks) {
            watchers.set(busName, callbacks);
            bus.log.push(['watchName', busName]);
            // The handle is whatever `watchName` returns; here the name.
            return busName;
        },
        unwatchName(busName) {
            watchers.delete(busName);
            bus.log.push(['unwatchName', busName]);
        },
        ownerPid(owner, answer) {
            pidQuestions.push({ owner, answer });
        },
        watchProperties(busName, objectPath, onChange) {
            const watch = { objectPath, onChange, reread: [], destroyed: false };
            watches.set(busName, watch);
            return {
                reread: (names) => watch.reread.push(names),
                destroy: () => {
                    watch.destroyed = true;
                },
            };
        },
        /** The name gains an owner, as the bus reports it. */
        appear(busName, owner) {
            watchers.get(busName)?.onAppeared(owner);
        },
        /** The name loses its owner, as the bus reports it. */
        vanish(busName) {
            watchers.get(busName)?.onVanished();
        },
        /** The bus answers the oldest unanswered pid question about `owner`. */
        answerPid(owner, pid) {
            const question = pidQuestions.find((question) => question.owner === owner);
            assert.ok(question, `no pid question was asked for ${owner}`);
            pidQuestions.splice(pidQuestions.indexOf(question), 1);
            question.answer(pid);
        },
        /** The oldest pid question about `owner`, for an answer that arrives late. */
        questionFor(owner) {
            return pidQuestions.find((question) => question.owner === owner);
        },
        /** A `PropertiesChanged` reaches the watch on `busName`. */
        serve(busName, changed, invalidated = []) {
            watches.get(busName)?.onChange(changed, invalidated);
        },
        watch(busName) {
            return watches.get(busName);
        },
    };
    return bus;
}

function fakeLog() {
    return {
        lines: [],
        info(message) {
            this.lines.push(['info', message]);
        },
        warn(message) {
            this.lines.push(['warn', message]);
        },
    };
}

// --- decodeServed ---

test('both placement words decode, and nothing else is asked for', () => {
    assert.deepEqual(decodeServed({ Edge: 'Bottom', HAlign: 'Left' }, []), {
        placement: { edge: 'Bottom', hAlign: 'Left' },
        reread: [],
        unknown: [],
    });
});

test('one word decodes on its own, beside properties that are not the placement', () => {
    assert.deepEqual(decodeServed({ Visible: false, TabCount: 2, Edge: 'Bottom' }, []), {
        placement: { edge: 'Bottom' },
        reread: [],
        unknown: [],
    });
});

test('an empty dictionary decodes to nothing', () => {
    assert.deepEqual(decodeServed({}, []), { placement: {}, reread: [], unknown: [] });
});

test('an unknown word is left out and named', () => {
    assert.deepEqual(decodeServed({ Edge: 'Sideways', HAlign: 'Center' }, []), {
        placement: { hAlign: 'Center' },
        reread: [],
        unknown: ['Edge=Sideways'],
    });
});

test('an invalidated placement name is a request to read it again, and only those', () => {
    assert.deepEqual(decodeServed({ Visible: true }, ['Edge', 'HAlign', 'TabCount']), {
        placement: {},
        reread: ['Edge', 'HAlign'],
        unknown: [],
    });
});

test('the slide toggle decodes as a boolean, beside the placement and on its own', () => {
    assert.deepEqual(decodeServed({ Edge: 'Top', SlideAnimationEnabled: false }, []), {
        placement: { edge: 'Top' },
        slideAnimation: false,
        reread: [],
        unknown: [],
    });
    assert.deepEqual(decodeServed({ SlideAnimationEnabled: true }, []), {
        placement: {},
        slideAnimation: true,
        reread: [],
        unknown: [],
    });
});

test('a slide toggle that is not a boolean is left out and named', () => {
    assert.deepEqual(decodeServed({ SlideAnimationEnabled: 'maybe' }, []), {
        placement: {},
        reread: [],
        unknown: ['SlideAnimationEnabled=maybe'],
    });
});

test('an invalidated slide toggle is a request to read it again', () => {
    assert.deepEqual(decodeServed({}, ['SlideAnimationEnabled', 'TabCount']), {
        placement: {},
        reread: ['SlideAnimationEnabled'],
        unknown: [],
    });
});

// --- the properties as GJS hands them over ---

/** A `GLib.Variant` that unpacks to `value`. */
function variant(value) {
    return { recursiveUnpack: () => value };
}

test('a change whose values are still variants moves the placement, and nothing is called unknown', () => {
    const bus = fakeBus();
    const log = fakeLog();
    const app = new DropTermApp({ bus, log }, CONTRACT);

    // The walk logged the first shape as `Edge=[object variant of type "s"]`.
    bus.serve(CONTRACT.appId, { Edge: variant('Bottom'), Visible: variant(false) }, []);
    bus.serve(CONTRACT.appId, variant({ HAlign: 'Right' }), []);

    assert.deepEqual(app.placement(), { edge: 'Bottom', hAlign: 'Right' });
    assert.deepEqual(log.lines, []);
});

test('a change of only wrapped properties that are not the placement still notes an older DropTerm', () => {
    const bus = fakeBus();
    const log = fakeLog();
    new DropTermApp({ bus, log }, CONTRACT);

    bus.serve(CONTRACT.appId, { Visible: variant(false), TabCount: variant(1) }, []);

    assert.equal(log.lines.length, 1);
    assert.match(log.lines[0][1], /serves no Edge or HAlign/);
});

test('a change whose slide toggle is still a variant is heard, and nothing is called unknown', () => {
    const bus = fakeBus();
    const log = fakeLog();
    const app = new DropTermApp({ bus, log }, CONTRACT);

    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: variant(false) }, []);

    assert.equal(app.slideAnimation(), false);
    assert.deepEqual(log.lines, []);
});

// --- DropTermApp on the bus ---

test('both identities are watched from the start, each at its own object path', () => {
    const bus = fakeBus();
    new DropTermApp({ bus, log: fakeLog() }, CONTRACT);

    const watched = bus.log.filter(([what]) => what === 'watchName').map(([, name]) => name);
    assert.deepEqual(watched, [CONTRACT.appId, CONTRACT.devAppId]);
    assert.equal(bus.watch(CONTRACT.appId).objectPath, CONTRACT.objectPath);
    assert.equal(bus.watch(CONTRACT.devAppId).objectPath, CONTRACT.devObjectPath);
});

test('the pid set follows the bus names: appeared adds, vanished removes, both identities', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    assert.deepEqual([...app.pids()], []);

    bus.appear(CONTRACT.appId, OWNER_A);
    bus.appear(CONTRACT.devAppId, OWNER_B);
    // Each owner is asked for its pid; until the bus answers, nothing is known.
    assert.deepEqual([...app.pids()], []);
    bus.answerPid(OWNER_A, 111);
    bus.answerPid(OWNER_B, 222);
    assert.deepEqual([...app.pids()].sort(), [111, 222]);

    bus.vanish(CONTRACT.appId);
    assert.deepEqual([...app.pids()], [222]);
});

test('a vanished name whose pid was never learned changes nothing', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    app.onChange((change) => heard.push(change));

    bus.appear(CONTRACT.appId, OWNER_A);
    bus.vanish(CONTRACT.appId);

    assert.deepEqual([...app.pids()], []);
    assert.deepEqual(heard, []);
});

test('a new owner replaces the old pid, and an answer about an owner already gone is dropped', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);

    bus.appear(CONTRACT.appId, OWNER_A);
    bus.appear(CONTRACT.appId, OWNER_B);
    bus.answerPid(OWNER_B, 222);
    bus.answerPid(OWNER_A, 111);

    assert.deepEqual([...app.pids()], [222]);
});

test('listeners hear a pid change and a placement change, each on its own, and nothing twice', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    app.onChange((change) => heard.push(change));

    bus.appear(CONTRACT.appId, OWNER_A);
    bus.answerPid(OWNER_A, 111);
    bus.serve(CONTRACT.appId, { Edge: 'Bottom' }, []);
    bus.serve(CONTRACT.appId, { Edge: 'Bottom' }, []);
    bus.serve(CONTRACT.appId, { Visible: false }, []);

    assert.deepEqual(heard, [{ pids: true }, { placement: true }]);
});

test('the placement is Top and Center until DropTerm says otherwise, and then one word at a time', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    assert.deepEqual(app.placement(), { edge: 'Top', hAlign: 'Center' });

    bus.serve(CONTRACT.appId, { Edge: 'Bottom', HAlign: 'Right' }, []);
    assert.deepEqual(app.placement(), { edge: 'Bottom', hAlign: 'Right' });

    bus.serve(CONTRACT.devAppId, { HAlign: 'Left' }, []);
    assert.deepEqual(app.placement(), { edge: 'Bottom', hAlign: 'Left' });
});

test('the slide is on until DropTerm says otherwise', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    assert.equal(app.slideAnimation(), true);

    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: false }, []);
    assert.equal(app.slideAnimation(), false);

    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: true }, []);
    assert.equal(app.slideAnimation(), true);
});

test('a slide toggle flip announces the slide alone, and the same value again announces nothing', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    app.onChange((change) => heard.push(change));

    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: false }, []);
    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: false }, []);
    bus.serve(CONTRACT.appId, { Visible: false }, []);

    assert.deepEqual(heard, [{ slide: true }]);
});

test('the three words in one change announce once, carrying each group that changed', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    app.onChange((change) => heard.push(change));

    bus.serve(CONTRACT.appId, { Edge: 'Bottom', HAlign: 'Left', SlideAnimationEnabled: false }, []);

    assert.deepEqual(heard, [{ placement: true, slide: true }]);
    assert.deepEqual(app.placement(), { edge: 'Bottom', hAlign: 'Left' });
    assert.equal(app.slideAnimation(), false);
});

test('an invalidated slide toggle is read again through the watch that reported it', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: false }, []);

    bus.serve(CONTRACT.appId, {}, ['SlideAnimationEnabled']);

    assert.deepEqual(bus.watch(CONTRACT.appId).reread, [['SlideAnimationEnabled']]);
});

test('a DropTerm that serves no slide toggle is read as sliding, and nothing is said about it', () => {
    const bus = fakeBus();
    const log = fakeLog();
    const app = new DropTermApp({ bus, log }, CONTRACT);

    bus.serve(CONTRACT.appId, { Visible: false, TabCount: 1 }, []);

    assert.equal(app.slideAnimation(), true);
    assert.ok(log.lines.every(([, message]) => !/slide/i.test(message)));
});

test('a slide toggle that is not a boolean is said once, and the last good value stands', () => {
    const bus = fakeBus();
    const log = fakeLog();
    const app = new DropTermApp({ bus, log }, CONTRACT);
    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: false }, []);

    bus.serve(CONTRACT.appId, { SlideAnimationEnabled: 'maybe' }, []);

    assert.equal(app.slideAnimation(), false);
    assert.equal(log.lines.length, 1);
    assert.equal(log.lines[0][0], 'warn');
    assert.match(log.lines[0][1], /SlideAnimationEnabled=maybe.*keeping the slide off/);
});

test('an unknown word keeps the last good placement and is said once', () => {
    const bus = fakeBus();
    const log = fakeLog();
    const app = new DropTermApp({ bus, log }, CONTRACT);
    bus.serve(CONTRACT.appId, { Edge: 'Bottom', HAlign: 'Left' }, []);

    bus.serve(CONTRACT.appId, { HAlign: 'Sideways' }, []);

    assert.deepEqual(app.placement(), { edge: 'Bottom', hAlign: 'Left' });
    assert.equal(log.lines.length, 1);
    assert.equal(log.lines[0][0], 'warn');
    assert.match(log.lines[0][1], /HAlign=Sideways.*keeping Bottom and Left/);
});

test('an invalidated placement name is read again through the watch that reported it', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    app.onChange((change) => heard.push(change));
    bus.serve(CONTRACT.appId, { Edge: 'Bottom' }, []);

    bus.serve(CONTRACT.appId, {}, ['HAlign', 'TabCount']);

    assert.deepEqual(bus.watch(CONTRACT.appId).reread, [['HAlign']]);
    assert.deepEqual(heard, [{ placement: true }]);
});

test('a DropTerm that serves no placement is said once, and the default stands', () => {
    const bus = fakeBus();
    const log = fakeLog();
    const app = new DropTermApp({ bus, log }, CONTRACT);

    bus.serve(CONTRACT.appId, { Visible: false, TabCount: 1 }, []);
    bus.serve(CONTRACT.appId, { Visible: true }, []);

    assert.deepEqual(app.placement(), { edge: 'Top', hAlign: 'Center' });
    assert.equal(log.lines.length, 1);
    assert.equal(log.lines[0][0], 'warn');
    assert.match(log.lines[0][1], /serves no Edge or HAlign/);
});

test('destroy stops every watch, and an answer that arrives after it reaches no listener', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    app.onChange((change) => heard.push(change));
    bus.appear(CONTRACT.appId, OWNER_A);
    const latePidAnswer = bus.questionFor(OWNER_A).answer;
    const lateProperties = bus.watch(CONTRACT.appId).onChange;

    app.destroy();
    latePidAnswer(111);
    lateProperties({ Edge: 'Bottom' }, []);

    const unwatched = bus.log.filter(([what]) => what === 'unwatchName').map(([, name]) => name);
    assert.deepEqual(unwatched.sort(), [CONTRACT.appId, CONTRACT.devAppId].sort());
    assert.equal(bus.watch(CONTRACT.appId).destroyed, true);
    assert.equal(bus.watch(CONTRACT.devAppId).destroyed, true);
    assert.deepEqual([...app.pids()], []);
    assert.deepEqual(heard, []);
});

test('a listener that stops its subscription hears nothing more', () => {
    const bus = fakeBus();
    const app = new DropTermApp({ bus, log: fakeLog() }, CONTRACT);
    const heard = [];
    const stop = app.onChange((change) => heard.push(change));
    bus.serve(CONTRACT.appId, { Edge: 'Bottom' }, []);

    stop();
    bus.serve(CONTRACT.appId, { HAlign: 'Left' }, []);

    assert.deepEqual(heard, [{ placement: true }]);
    assert.deepEqual(app.placement(), { edge: 'Bottom', hAlign: 'Left' });
});
