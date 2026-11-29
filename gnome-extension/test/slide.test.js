import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CONTRACT } from '../contract.js';
import { DURATION_MS, offset, reverse, shouldSlide, start, translation } from '../slide.js';

// The numbers are the app's own (`dropterm/src/core/slide.rs`, its
// tests): the extension's slide moves the window by the same curve.

// --- start ---

test('a show starts from the full distance, a hide from rest', () => {
    assert.deepEqual(start('In', 835), { direction: 'In', from: 835, distance: 835 });
    assert.deepEqual(start('Out', 835), { direction: 'Out', from: 0, distance: 835 });
});

// --- offset: a show (cubic ease-out, from -> rest) ---

test('a show starts at the from offset exactly', () => {
    assert.equal(offset(start('In', 835), 0), 835);
});

test('a show rests exactly at completion, and stays there', () => {
    const show = start('In', 835);
    assert.equal(offset(show, DURATION_MS), 0);
    assert.equal(offset(show, DURATION_MS * 10), 0);
});

test('a show decays monotonically, from the full distance and from a mid offset', () => {
    for (const from of [835, 412.5]) {
        const show = { direction: 'In', from, distance: 835 };
        let last = from;
        for (let ms = 0; ms <= DURATION_MS; ms += 8) {
            const now = offset(show, ms);
            assert.ok(now <= last, `offset grew at ${ms} ms from ${from}: ${now} > ${last}`);
            assert.ok(now >= 0, `offset flipped sign at ${ms} ms from ${from}: ${now}`);
            last = now;
        }
    }
});

test('a show eighths the offset at its midpoint', () => {
    // Cubic ease-out at half the duration: (1 - 1/2)^3 = 1/8.
    assert.equal(offset(start('In', 800), DURATION_MS / 2), 100);
});

// --- offset: a hide (cubic ease-in, from -> distance) ---

test('a hide starts at the from offset exactly', () => {
    assert.equal(offset(start('Out', 835), 0), 0);
});

test('a hide reaches the distance exactly at completion, with no sub-pixel residue', () => {
    const hide = { direction: 'Out', from: 0.1, distance: 835.7 };
    assert.equal(offset(hide, DURATION_MS), 835.7);
    assert.equal(offset(hide, DURATION_MS * 10), 835.7);
});

test('a hide grows monotonically toward the distance', () => {
    for (const from of [0, 412.5]) {
        const hide = { direction: 'Out', from, distance: 835 };
        let last = from;
        for (let ms = 0; ms <= DURATION_MS; ms += 8) {
            const now = offset(hide, ms);
            assert.ok(now >= last, `offset fell at ${ms} ms from ${from}: ${now} < ${last}`);
            assert.ok(now <= 835, `offset overshot the distance at ${ms} ms: ${now}`);
            last = now;
        }
    }
});

test('a hide covers an eighth of the gap at its midpoint', () => {
    // Cubic ease-in at half the duration: (1/2)^3 = 1/8 of the gap.
    assert.equal(offset(start('Out', 800), DURATION_MS / 2), 100);
});

test('an elapsed before the start or after the end is clamped to the endpoints', () => {
    const show = start('In', 835);
    assert.equal(offset(show, -50), offset(show, 0));
    assert.equal(offset(start('Out', 835), -50), 0);
});

// --- reverse ---

test('a reversed slide starts exactly where the old slide stood', () => {
    // No teleport: the reversed slide's frame-0 offset equals the old
    // slide's offset at the reversal instant.
    const showing = start('In', 835);
    assert.equal(offset(reverse(showing, 40), 0), offset(showing, 40));

    const hiding = start('Out', 835);
    assert.equal(offset(reverse(hiding, 72), 0), offset(hiding, 72));
});

test('a reversal never teleports, at any instant of either direction', () => {
    for (const first of [start('In', 835), start('Out', 835)]) {
        for (let ms = 0; ms <= DURATION_MS; ms += 1) {
            assert.ok(
                Object.is(offset(reverse(first, ms), 0), offset(first, ms)),
                `${first.direction} at ${ms} ms`,
            );
        }
    }
});

test('a reversal flips the direction and keeps the distance', () => {
    const reversedShow = reverse(start('In', 835), 40);
    assert.equal(reversedShow.direction, 'Out');
    assert.equal(reversedShow.distance, 835);

    const reversedHide = reverse(start('Out', 835), 40);
    assert.equal(reversedHide.direction, 'In');
    assert.equal(reversedHide.distance, 835);
});

test('a reversal at rest targets the full distance', () => {
    const reversed = reverse(start('In', 835), DURATION_MS);
    assert.equal(offset(reversed, 0), 0);
    assert.equal(offset(reversed, DURATION_MS), 835);
});

// --- translation ---

test('the Top edge negates the offset, the Bottom edge passes it through', () => {
    assert.equal(translation('Top', 300), -300);
    assert.equal(translation('Bottom', 300), 300);
});

test('rest is zero on both edges, with no negative zero', () => {
    assert.ok(Object.is(translation('Top', 0), 0));
    assert.ok(Object.is(translation('Bottom', 0), 0));
});

// --- the duration ---

test('the duration is the number the contract carries', () => {
    assert.equal(DURATION_MS, Number(CONTRACT.slideDurationMs));
    assert.equal(DURATION_MS, 150);
});

test('the duration stays within the GNOME map effect, which resets the translation where it ends', () => {
    // GNOME 48 completes its own map effect after 150 ms and there sets
    // the actor's translation back to rest (windowManager.js,
    // SHOW_WINDOW_ANIMATION_TIME and _mapWindowDone). A longer slide
    // would be cut there, so the app's duration cannot grow past it
    // without this extension changing too.
    assert.ok(DURATION_MS <= 150, `the slide runs ${DURATION_MS} ms`);
});

// --- shouldSlide ---

test('the slide plays only when the toggle, the animations setting, and the overview all say yes', () => {
    const yes = { slideAnimation: true, animationsEnabled: true, overviewVisible: false };
    assert.equal(shouldSlide(yes), true);
    assert.equal(shouldSlide({ ...yes, slideAnimation: false }), false);
    assert.equal(shouldSlide({ ...yes, animationsEnabled: false }), false);
    assert.equal(shouldSlide({ ...yes, overviewVisible: true }), false);
});
