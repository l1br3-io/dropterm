import assert from 'node:assert/strict';
import { test } from 'node:test';
import { CONTRACT } from '../contract.js';

test('the contract carries exactly the seven words both sides pin', () => {
    assert.deepEqual(Object.keys(CONTRACT).sort(), [
        'appId',
        'devAppId',
        'devObjectPath',
        'interface',
        'objectPath',
        'slideDurationMs',
        'terminalTitle',
    ]);
});

test('the contract carries the slide duration as a whole number of milliseconds', () => {
    assert.equal(Number(CONTRACT.slideDurationMs), 150);
    assert.ok(Number.isInteger(Number(CONTRACT.slideDurationMs)));
});

test('the contract names the release identity: its bus name and its object path', () => {
    assert.equal(CONTRACT.appId, 'io.github.l1br3_io.dropterm');
    assert.equal(CONTRACT.objectPath, '/io/github/l1br3_io/dropterm');
});

test('the contract names the dev identity: its bus name and its object path', () => {
    assert.equal(CONTRACT.devAppId, 'io.github.l1br3_io.dropterm.Dev');
    assert.equal(CONTRACT.devObjectPath, '/io/github/l1br3_io/dropterm/Dev');
});

test('the contract names the V1 interface, the same under both identities', () => {
    assert.equal(CONTRACT.interface, 'io.github.l1br3_io.dropterm.V1');
});

test('the contract names the terminal window by its title', () => {
    assert.equal(CONTRACT.terminalTitle, 'DropTerm');
});

test('the contract is frozen, so nothing in the Shell process can bend it', () => {
    assert.ok(Object.isFrozen(CONTRACT));
});
