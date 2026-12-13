// Independent benchmark only. Keep the release adapter in the same
// translation unit, so a batched loop may inline the per-cell helper.
#include "../../native/ghostty.c"
#include <assert.h>
#include <string.h>

Vt *fixture(uint16_t cols, uint16_t rows, const uint8_t *bytes, size_t len) {
    GhosttyColorRgb colors[258] = {0};
    for (int i = 0; i < 258; ++i) colors[i].r = i;
    Vt *vt;
    // The fixed corpus sends no queries or synchronized updates.
    assert(gladtermvt_new(&vt, cols, rows, colors, NULL, NULL, NULL) == GHOSTTY_SUCCESS);
    gladtermvt_write(vt, bytes, len);
    return vt;
}

void begin(Vt *vt) {
    Meta m;
    assert(gladtermvt_frame(vt, false, &m) == GHOSTTY_SUCCESS);
}

// A borrowed raw row can be much cheaper for ordinary ASCII. No reliance
// on Ghostty's private packed-cell bit positions. Any exceptional cell
// sends this entire row down the general conversion path.
static bool ascii_row(Vt *vt, Cell *out, uint8_t *text) {
    GhosttyRow row;
    bool styled, grapheme;
    assert(!ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_RAW, &row));
    assert(!ghostty_row_get(row, GHOSTTY_ROW_DATA_STYLED, &styled));
    assert(!ghostty_row_get(row, GHOSTTY_ROW_DATA_GRAPHEME, &grapheme));
    if (styled || grapheme) return false;
    GhosttyCellsView raw;
    assert(!ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW, &raw));
    for (size_t i = 0; i < raw.len; i++) {
        uint32_t cp;
        GhosttyCellWide wide;
        GhosttyCellContentTag tag;
        assert(!ghostty_cell_get(raw.ptr[i], GHOSTTY_CELL_DATA_CONTENT_TAG, &tag));
        assert(!ghostty_cell_get(raw.ptr[i], GHOSTTY_CELL_DATA_WIDE, &wide));
        assert(!ghostty_cell_get(raw.ptr[i], GHOSTTY_CELL_DATA_CODEPOINT, &cp));
        if (tag != GHOSTTY_CELL_CONTENT_CODEPOINT || wide != GHOSTTY_CELL_WIDE_NARROW || cp >= 128)
            return false;
        text[i] = cp;
        out[i] = (Cell){ .fg = vt->fg, .bg = vt->bg, .width = 1,
            .text = { .ptr = text + i, .len = cp != 0 } };
    }
    return true;
}

void batch(Vt *vt, Cell *out, uint8_t *text, size_t cap, bool fast) {
    if (fast && cap >= vt->meta.cols && ascii_row(vt, out, text)) return;
    for (size_t i = 0; i < vt->meta.cols; i++) {
        Cell *c = &out[i];
        assert(!gladtermvt_cell(vt, c));
        if (!c->width || !c->text.len) continue;
        // The real adapter reuses a single UTF-8 scratch buffer. Holding
        // a row across FFI requires independent storage for the text.
        assert(c->text.len <= cap);
        memcpy(text, c->text.ptr, c->text.len);
        c->text.ptr = text;
        text += c->text.len;
        cap -= c->text.len;
    }
}
