/**
 * DropTerm as the Shell sees it: its two bus names, the pid behind
 * each, and the words the app serves on its V1 interface: the
 * placement, and whether the terminal window slides.
 *
 * The Shell's main thread is the compositor, so nothing here waits on
 * the bus. Every answer arrives through the `bus` object, which is
 * injected: `extension.js` is the only file that builds it over Gio, so
 * this module names no Shell type and node can run it over a fake.
 *
 * The bus object has four members:
 *
 * - `watchName(busName, { onAppeared, onVanished })` reports each change
 *   of the name's owner. It answers with the id that `unwatchName(id)`
 *   takes to stop the reports.
 * - `ownerPid(ownerName, callback)` asks the bus which process owns a
 *   unique name, and answers off the main thread's critical path.
 * - `watchProperties(busName, objectPath, onChange)` follows an object's
 *   properties and hands `onChange(changed, invalidated)` each
 *   `PropertiesChanged`. The properties arrive as GJS handed them to
 *   the bus object, so their values may still be `GLib.Variant`s
 *   (`plainProperties` is where they become plain). It answers with a
 *   handle that can `reread(names)` and `destroy()`.
 */

const EDGES = ['Top', 'Bottom'];
const ALIGNMENTS = ['Left', 'Center', 'Right'];
const SLIDE_TOGGLE = 'SlideAnimationEnabled';
const DEFAULT_PLACEMENT = Object.freeze({ edge: 'Top', hAlign: 'Center' });

/**
 * What one `PropertiesChanged` says about the three words this
 * extension reads.
 *
 * The placement words are the configuration file's own, as DropTerm
 * serves them, so there is nothing to map; the slide toggle is a
 * boolean. A word this extension does not know, or a toggle that is
 * not a boolean, is left out and named in `unknown`: the caller keeps
 * the last good value and says so once.
 *
 * @param {Record<string, unknown>} changed The changed properties, as plain values.
 * @param {string[]} invalidated The names whose values the sender dropped.
 * @returns {{
 *     placement: { edge?: 'Top' | 'Bottom', hAlign?: 'Left' | 'Center' | 'Right' },
 *     slideAnimation?: boolean,
 *     reread: string[],
 *     unknown: string[],
 * }}
 */
export function decodeServed(changed, invalidated = []) {
    const placement = {};
    const slide = {};
    const reread = [];
    const unknown = [];
    for (const [name, value] of Object.entries(changed)) {
        if (name === 'Edge' && EDGES.includes(value)) {
            placement.edge = value;
        } else if (name === 'HAlign' && ALIGNMENTS.includes(value)) {
            placement.hAlign = value;
        } else if (name === SLIDE_TOGGLE && typeof value === 'boolean') {
            slide.slideAnimation = value;
        } else if (name === 'Edge' || name === 'HAlign' || name === SLIDE_TOGGLE) {
            unknown.push(`${name}=${String(value)}`);
        }
    }
    for (const name of invalidated) {
        if (name === 'Edge' || name === 'HAlign' || name === SLIDE_TOGGLE) {
            reread.push(name);
        }
    }
    return { placement, ...slide, reread, unknown };
}

/**
 * The changed properties as a plain object with plain values.
 *
 * GJS hands a property of an `a{sv}` over as a `GLib.Variant`, and
 * `deepUnpack()` leaves it one: only `recursiveUnpack()` goes into a
 * `v` (gjs 1.82.3, `modules/core/overrides/GLib.js`,
 * `_unpackVariant`). So `changed` arrives as the whole dictionary in a
 * variant, or as an object whose values are still variants. Each is
 * unpacked here, once, and a value already plain is let through.
 * `null` stays: a cached property the sender no longer serves.
 *
 * @param {object} changed
 * @returns {Record<string, unknown>}
 */
function plainProperties(changed) {
    const plain = {};
    for (const [name, value] of Object.entries(plainValue(changed))) {
        plain[name] = plainValue(value);
    }
    return plain;
}

function plainValue(value) {
    return typeof value?.recursiveUnpack === 'function' ? value.recursiveUnpack() : value;
}

/**
 * DropTerm's presence on the session bus, for the window manager to
 * match windows by and to place them by.
 */
export class DropTermApp {
    #bus;
    #log;
    /** The identities on the bus: the release app and the dev app. */
    #identities;
    /** For each bus name, the pid its owner runs as, once the bus said so. */
    #owners = new Map();
    /** For each bus name, the owner its last pid question was asked for. */
    #asked = new Map();
    #placement = { ...DEFAULT_PLACEMENT };
    #listeners = new Set();
    /** The ids the name watches answered with, for `unwatchName`. */
    #nameWatches = [];
    /** The property watches, each holding its handle: [{ busName, handle }]. */
    #propertyWatches = [];
    /** The bus names a placement word was accepted from. */
    #placedFrom = new Set();
    /** The bus names already reported as serving no placement. */
    #noPlacementNoted = new Set();
    /** Whether the terminal window slides: the configuration's
     * `slide_animation_enabled`, on until DropTerm says otherwise. */
    #slideAnimation = true;

    /**
     * @param {{ bus: object, log: { info(message: string): void, warn(message: string): void } }} peers
     * @param {Readonly<{ appId: string, devAppId: string, objectPath: string, devObjectPath: string }>} contract
     */
    constructor({ bus, log }, contract) {
        this.#bus = bus;
        this.#log = log;
        this.contract = contract;
        this.#identities = [
            { busName: contract.appId, objectPath: contract.objectPath },
            { busName: contract.devAppId, objectPath: contract.devObjectPath },
        ];
        for (const { busName, objectPath } of this.#identities) {
            this.#nameWatches.push(
                this.#bus.watchName(busName, {
                    onAppeared: (owner) => this.#ownerAppeared(busName, owner),
                    onVanished: () => this.#ownerVanished(busName),
                }),
            );
            const handle = this.#bus.watchProperties(busName, objectPath, (changed, invalidated) =>
                this.#propertiesChanged(busName, changed, invalidated),
            );
            this.#propertyWatches.push({ busName, handle });
        }
    }

    /**
     * The pids behind DropTerm's bus names right now. A name whose owner
     * is not known yet contributes nothing.
     *
     * @returns {Set<number>}
     */
    pids() {
        return new Set(this.#owners.values());
    }

    /**
     * The placement DropTerm last served. `Top` and `Center` until an
     * answer says otherwise, which is what a DropTerm too old to serve
     * `Edge` and `HAlign` is placed by.
     *
     * @returns {{ edge: 'Top' | 'Bottom', hAlign: 'Left' | 'Center' | 'Right' }}
     */
    placement() {
        return { ...this.#placement };
    }

    /**
     * Whether the terminal window slides with its show and hide. `true`
     * until DropTerm says otherwise, which is also what a DropTerm too
     * old to serve the toggle is read as: the configuration's default.
     *
     * @returns {boolean}
     */
    slideAnimation() {
        return this.#slideAnimation;
    }

    /**
     * Reports each change of the pid set, of the placement, or of the
     * slide toggle. `callback` runs once per change with the groups
     * that changed: `{ pids: true }`, `{ placement: true }`,
     * `{ slide: true }`, or more than one when one message carried
     * them. The returned function stops the reports.
     *
     * @param {(change: { pids?: true, placement?: true, slide?: true }) => void} callback
     * @returns {() => void}
     */
    onChange(callback) {
        this.#listeners.add(callback);
        return () => {
            this.#listeners.delete(callback);
        };
    }

    /** Stops every watch; no callback runs after it. */
    destroy() {
        for (const watchId of this.#nameWatches) {
            this.#bus.unwatchName(watchId);
        }
        this.#nameWatches = [];
        for (const { handle } of this.#propertyWatches) {
            handle.destroy();
        }
        this.#propertyWatches = [];
        this.#listeners.clear();
        this.#owners.clear();
        this.#asked.clear();
    }

    #ownerAppeared(busName, owner) {
        this.#asked.set(busName, owner);
        this.#bus.ownerPid(owner, (pid) => this.#ownerPidHeard(busName, owner, pid));
    }

    #ownerPidHeard(busName, owner, pid) {
        // An answer about an owner already gone describes nobody. The
        // next appearance asks again.
        if (this.#asked.get(busName) !== owner) {
            return;
        }
        if (this.#owners.get(busName) === pid) {
            return;
        }
        this.#owners.set(busName, pid);
        this.#announce({ pids: true });
    }

    #ownerVanished(busName) {
        this.#asked.delete(busName);
        if (!this.#owners.delete(busName)) {
            return;
        }
        this.#announce({ pids: true });
    }

    #propertiesChanged(busName, changed, invalidated) {
        const heard = plainProperties(changed);
        const { placement, slideAnimation, reread, unknown } = decodeServed(heard, invalidated);
        for (const word of unknown) {
            if (word.startsWith(`${SLIDE_TOGGLE}=`)) {
                const kept = this.#slideAnimation ? 'on' : 'off';
                this.#log.warn(
                    `dropterm extension: DropTerm served a slide word this extension does not know (${word}); keeping the slide ${kept}`,
                );
            } else {
                const kept = `${this.#placement.edge} and ${this.#placement.hAlign}`;
                this.#log.warn(
                    `dropterm extension: DropTerm served a placement word this extension does not know (${word}); keeping ${kept}`,
                );
            }
        }
        if (reread.length > 0) {
            const watch = this.#propertyWatches.find((watch) => watch.busName === busName);
            watch.handle.reread(reread);
        }
        const known = Object.keys(placement).length > 0;
        if (known) {
            this.#placedFrom.add(busName);
        } else if (
            ('Visible' in heard || 'TabCount' in heard) &&
            !this.#placedFrom.has(busName) &&
            !this.#noPlacementNoted.has(busName)
        ) {
            // V1 answered and carried no placement: a DropTerm older
            // than these two properties. Said once, then the default
            // stands for the rest of the session.
            this.#noPlacementNoted.add(busName);
            this.#log.warn(
                `dropterm extension: DropTerm at ${busName} serves no Edge or HAlign (a build older than the extension); its window is placed Top and Center`,
            );
        }
        const change = {};
        if (known) {
            const next = { ...this.#placement, ...placement };
            if (next.edge !== this.#placement.edge || next.hAlign !== this.#placement.hAlign) {
                this.#placement = next;
                change.placement = true;
            }
        }
        if (slideAnimation !== undefined && slideAnimation !== this.#slideAnimation) {
            this.#slideAnimation = slideAnimation;
            change.slide = true;
        }
        if (Object.keys(change).length > 0) {
            this.#announce(change);
        }
    }

    #announce(change) {
        for (const listener of this.#listeners) {
            listener(change);
        }
    }
}
