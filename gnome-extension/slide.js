import { CONTRACT } from './contract.js';

/**
 * One slide's length, in milliseconds: the app's own `SLIDE_DURATION_MS`
 * (`dropterm/src/core/slide.rs`). The contract carries it, and a Rust
 * test holds the two equal, so the window slides for as long on GNOME
 * as the drawer does on a layer-shell desktop.
 */
export const DURATION_MS = Number(CONTRACT.slideDurationMs);

/**
 * The slide that begins now. `In` brings the window to rest from the
 * full distance; `Out` takes it from rest to the full distance. A
 * slide is plain data, `{ direction, from, distance }`: offsets are
 * edge-space, `0` is the resting place, `distance` the hidden one.
 */
export function start(direction, distance) {
    return { direction, from: direction === 'In' ? distance : 0, distance };
}

/**
 * Where the window stands `elapsedMs` into `slide`, as an edge-space
 * offset. This is the app's own curve (`slide::offset`), so both
 * desktops move alike: cubic ease-out in, cubic ease-in out, and the
 * endpoint returned directly once the duration has passed, because
 * `from + (distance - from)` is not float-exact and a finished slide
 * has to stand exactly where a resting or a hidden one does.
 */
export function offset(slide, elapsedMs) {
    const progress = Math.min(Math.max(elapsedMs / DURATION_MS, 0), 1);
    if (progress >= 1) {
        return slide.direction === 'In' ? 0 : slide.distance;
    }
    return slide.direction === 'In'
        ? slide.from * (1 - progress) ** 3
        : slide.from + (slide.distance - slide.from) * progress ** 3;
}

/**
 * `slide` turned around at `elapsedMs`: the offset it stands at becomes
 * the new start, the direction flips, the distance stays, and the new
 * slide runs the full duration again. Nothing teleports: the reversed
 * slide's first frame is exactly where the old one stood.
 */
export function reverse(slide, elapsedMs) {
    return {
        direction: slide.direction === 'In' ? 'Out' : 'In',
        from: offset(slide, elapsedMs),
        distance: slide.distance,
    };
}

/**
 * An edge-space offset as the window's own translation: `Top` slides
 * upward, which is negative; `Bottom` slides downward.
 */
export function translation(edge, offsetPx) {
    if (offsetPx === 0) {
        return 0;
    }
    return edge === 'Bottom' ? offsetPx : -offsetPx;
}

/**
 * Whether a managed window's effect is replaced by the slide. The
 * toggle is DropTerm's; the other two are the Shell's own conditions
 * for animating a window, as far as an extension can read them. A
 * slide against any of the three would be motion the desktop or the
 * user asked not to see. The Shell keeps two more to itself, a
 * workspace-switch gesture and the overview's closing, and neither is
 * mirrored here: the first is a private field, and the entry file
 * reads the second into `overviewVisible` for the Shell's own meaning.
 */
export function shouldSlide({ slideAnimation, animationsEnabled, overviewVisible }) {
    return slideAnimation && animationsEnabled && !overviewVisible;
}
