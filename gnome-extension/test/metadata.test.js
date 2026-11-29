import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const metadata = JSON.parse(readFileSync(new URL('../metadata.json', import.meta.url), 'utf8'));

test('metadata.json carries the five keys the extension ships, and no others', () => {
    assert.deepEqual(Object.keys(metadata).sort(), [
        'description',
        'name',
        'shell-version',
        'uuid',
        'version-name',
    ]);
    for (const key of ['uuid', 'name', 'description', 'version-name']) {
        assert.equal(typeof metadata[key], 'string', key);
        assert.ok(metadata[key].length > 0, `${key} is not empty`);
    }
});

test('the uuid is the one chosen at the spec, and it obeys the published rule', () => {
    // The rule (gjs.guide, Anatomy of an Extension): two parts around
    // one `@`, each of letters, digits, period, underscore, and hyphen.
    // The install directory is named by it, and it is never renamed.
    assert.equal(metadata.uuid, 'dropterm@l1br3-io.github.io');
    assert.match(metadata.uuid, /^[A-Za-z0-9._-]+@[A-Za-z0-9._-]+$/);
});

test('shell-version is exactly ["48"], the major number alone', () => {
    // Since GNOME 40 the entry is the major version; the Shell matches
    // it by string prefix, so "48" covers every 48.x.
    assert.deepEqual(metadata['shell-version'], ['48']);
});

test('version-name is a version the Shell accepts', () => {
    // The Shell's rule for the field: 1 to 16 characters of letters,
    // digits, space, and period, with at least one letter or digit. It
    // equals the crate version; a Rust test holds it to that.
    assert.match(metadata['version-name'], /^(?!^[. ]+$)[a-zA-Z0-9 .]{1,16}$/);
    assert.match(metadata['version-name'], /^\d+\.\d+\.\d+$/);
});

test('the description says what the extension does: places the terminal, and slides it', () => {
    // The Extensions app shows this sentence to the person deciding
    // whether to switch the extension on.
    assert.match(metadata.description, /edge of the screen/);
    assert.match(metadata.description, /slides it in and out/);
});
