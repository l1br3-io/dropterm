import assert from 'node:assert/strict';
import { test } from 'node:test';
import { targetRect } from '../geometry.js';

// A primary monitor that stands beside another one, under a top bar: the work
// area starts away from zero, so a rect that ignores the work area's own origin
// is off by the whole offset.
const workArea = { x: 1920, y: 27, width: 1920, height: 1053 };
const size = { width: 960, height: 400 };

const PLACEMENTS = [
    { name: 'Top and Left', edge: 'Top', hAlign: 'Left', x: 1920, y: 27 },
    { name: 'Top and Center', edge: 'Top', hAlign: 'Center', x: 2400, y: 27 },
    { name: 'Top and Right', edge: 'Top', hAlign: 'Right', x: 2880, y: 27 },
    { name: 'Bottom and Left', edge: 'Bottom', hAlign: 'Left', x: 1920, y: 680 },
    { name: 'Bottom and Center', edge: 'Bottom', hAlign: 'Center', x: 2400, y: 680 },
    { name: 'Bottom and Right', edge: 'Bottom', hAlign: 'Right', x: 2880, y: 680 },
];

for (const { name, edge, hAlign, x, y } of PLACEMENTS) {
    test(`${name}: the window sits at that edge, over that much of the free width`, () => {
        const rect = targetRect({ workArea, size, edge, hAlign });

        assert.deepEqual(rect, { x, y, width: 960, height: 400 });
        assert.ok(Object.values(rect).every(Number.isInteger), 'every value is whole');
    });
}

test('a window wider than the work area is clamped to its width and keeps its height', () => {
    const rect = targetRect({
        workArea,
        size: { width: 3000, height: 400 },
        edge: 'Top',
        hAlign: 'Center',
    });

    assert.deepEqual(rect, { x: 1920, y: 27, width: 1920, height: 400 });
});

test('a window taller than the work area is clamped to its height and keeps its width', () => {
    const rect = targetRect({
        workArea,
        size: { width: 960, height: 2000 },
        edge: 'Bottom',
        hAlign: 'Left',
    });

    assert.deepEqual(rect, { x: 1920, y: 27, width: 960, height: 1053 });
});

test('a clamped width leaves no free width, so no alignment can move the window', () => {
    for (const hAlign of ['Left', 'Center', 'Right']) {
        const rect = targetRect({
            workArea,
            size: { width: 3000, height: 400 },
            edge: 'Top',
            hAlign,
        });

        assert.equal(rect.x, 1920, hAlign);
    }
});

test('Center floors an odd free width, so the window sits left of the exact middle', () => {
    // 961 free columns: half is 480.5, and the floor leaves the wider gap on the right.
    const rect = targetRect({
        workArea,
        size: { width: 959, height: 400 },
        edge: 'Top',
        hAlign: 'Center',
    });

    assert.deepEqual(rect, { x: 2400, y: 27, width: 959, height: 400 });
});
