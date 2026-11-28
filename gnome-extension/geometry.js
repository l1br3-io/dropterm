const ALIGN = { Left: 0, Center: 0.5, Right: 1 };

/**
 * Where a managed window belongs: at an edge of the primary monitor's work
 * area, over the width the window leaves free.
 *
 * The window keeps the size DropTerm opened it with. A smaller size would
 * throw away a border resize at the next show; the window work's run-scoped
 * size memory (D4) says a resize survives the show.
 *
 * Every value is a whole number when the work area and the size are whole,
 * which is what the Shell reports for both.
 *
 * @param {object} placement
 * @param {{x: number, y: number, width: number, height: number}} placement.workArea
 * @param {{width: number, height: number}} placement.size
 * @param {'Top'|'Bottom'} placement.edge
 * @param {'Left'|'Center'|'Right'} placement.hAlign
 * @returns {{x: number, y: number, width: number, height: number}}
 */
export function targetRect({ workArea, size, edge, hAlign }) {
    const width = Math.min(size.width, workArea.width);
    const height = Math.min(size.height, workArea.height);
    return {
        x: workArea.x + Math.floor((workArea.width - width) * ALIGN[hAlign]),
        y: edge === 'Bottom' ? workArea.y + workArea.height - height : workArea.y,
        width,
        height,
    };
}
