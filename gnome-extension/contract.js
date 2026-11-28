/**
 * The words both sides of the companion pin (F2).
 *
 * DropTerm embeds the object literal below at build time, and a test
 * holds every value against the binary's own constants, so the
 * extension and the app cannot drift apart unnoticed. The Rust side
 * reads the literal by its shape: one plain member per line, a bare
 * key and a single-quoted value, and nothing after the literal's
 * closing line. That shape is also why the slide's duration is a
 * string here: the extension parses it, and the Rust pin holds it
 * equal to the app's own `SLIDE_DURATION_MS`, so both desktops slide
 * for the same time.
 */
export const CONTRACT = Object.freeze({
    appId: 'io.github.l1br3_io.dropterm',
    devAppId: 'io.github.l1br3_io.dropterm.Dev',
    interface: 'io.github.l1br3_io.dropterm.V1',
    objectPath: '/io/github/l1br3_io/dropterm',
    devObjectPath: '/io/github/l1br3_io/dropterm/Dev',
    terminalTitle: 'DropTerm',
    slideDurationMs: '150',
});
