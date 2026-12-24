// C owns the libghostty handles and all borrowed row/cell iterators.
// Only the two plain value records below cross into Rust. Keep in sync
// with src/ghostty.rs. Column widths come from libghostty, never from UTF-8.
#include <ghostty/vt.h>
#include <stdlib.h>

#define TRY(call) do { GhosttyResult r = (call); if (r != GHOSTTY_SUCCESS) return r; } while (0)
enum { HISTORY = 4000 };

typedef struct {
    size_t history, offset;
    uint16_t cols, rows, x, y;
    bool cursor, alternate, modes[9];
} Meta;

typedef struct {
    GhosttyColorRgb fg, bg;
    uint8_t style, width;
    GhosttyString text;
} Cell;

typedef struct {
    GhosttyTerminal term;
    GhosttyRenderState state;
    GhosttyRenderStateRowIterator rows;
    GhosttyRenderStateRowCells cells;
    GhosttyBuffer text;
    GhosttyColorRgb fg, bg;
    Meta meta;
    GhosttyResult held_result;
    void *context;
    void (*reply)(void *, const uint8_t *, size_t);
    void (*hold)(void *, bool);
} Vt;

static void reply(GhosttyTerminal term, void *userdata, const uint8_t *bytes, size_t len) {
    (void)term;
    Vt *vt = userdata;
    if (len) vt->reply(vt->context, bytes, len);
}

static bool size_query(GhosttyTerminal term, void *userdata, GhosttySizeReportSize *size) {
    (void)userdata;
    size->cell_width = 9;
    size->cell_height = 19;
    return ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_COLS, &size->columns) == GHOSTTY_SUCCESS &&
           ghostty_terminal_get(term, GHOSTTY_TERMINAL_DATA_ROWS, &size->rows) == GHOSTTY_SUCCESS;
}

// libghostty frees history in whole pages. Bound the interactive window
// separately, and keep the bottom pinned when the user returns to live output.
static GhosttyTerminalScrollbar scrollbar(Vt *vt) {
    GhosttyTerminalScrollbar bar;
    ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_SCROLLBAR, &bar);
    return bar;
}

size_t gladtermvt_offset(Vt *vt) {
    GhosttyTerminalScrollbar bar = scrollbar(vt);
    return bar.total - bar.len - bar.offset;
}

bool gladtermvt_reports_focus(Vt *vt) {
    GhosttyTerminalModeConfig mode = { .mode = GHOSTTY_MODE_FOCUS_EVENT };
    return ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_MODE, &mode) == GHOSTTY_SUCCESS && mode.value;
}

void gladtermvt_scroll(Vt *vt, int32_t delta) {
    GhosttyTerminalScrollbar bar = scrollbar(vt);
    int64_t history = bar.total - bar.len;
    int64_t offset = history - (int64_t)bar.offset;
    if (offset > HISTORY) offset = HISTORY;
    offset += delta;
    if (offset > HISTORY) offset = HISTORY;
    if (offset > history) offset = history;
    GhosttyTerminalScrollViewport target = { .tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM };
    if (offset > 0) {
        target.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW;
        target.value.row = history - offset;
    }
    ghostty_terminal_scroll_viewport(vt->term, target);
}

GhosttyResult gladtermvt_clear_scrollback(Vt *vt) {
    // The limit applies to the primary screen even when a TUI is active.
    GhosttyTerminalScreen screen;
    TRY(ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &screen));
    if (screen == GHOSTTY_TERMINAL_SCREEN_ALTERNATE) return GHOSTTY_SUCCESS;

    // A zero byte limit erases retained rows without touching the VT parser.
    size_t bytes, zero = 0;
    TRY(ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES, &bytes));
    TRY(ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &zero));
    return ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes);
}

static GhosttyResult capture(Vt *vt) {
    // Output can move a scrolled viewport past our logical limit just
    // before DECSET 2026 in the same read. Clamp before taking either
    // kind of snapshot. This adjusts the viewport without writing VT.
    if (gladtermvt_offset(vt) > HISTORY) gladtermvt_scroll(vt, 0);
    TRY(ghostty_render_state_update(vt->state, vt->term));
    Meta *m = &vt->meta;
    // DECCOLM can change the grid without a host resize.
    TRY(ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_COLS, &m->cols));
    TRY(ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_ROWS, &m->rows));
    TRY(ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_COLOR_FOREGROUND, &vt->fg));
    TRY(ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_COLOR_BACKGROUND, &vt->bg));
    GhosttyTerminalScrollbar bar = scrollbar(vt);
    m->history = bar.total - bar.len;
    m->offset = m->history - bar.offset;
    if (m->history > HISTORY) m->history = HISTORY;
    GhosttyRenderStateCursor cursor = GHOSTTY_INIT_SIZED(GhosttyRenderStateCursor);
    TRY(ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_CURSOR, &cursor));
    m->cursor = !m->offset && cursor.visible && cursor.viewport_has_value;
    m->x = cursor.viewport_x;
    m->y = cursor.viewport_y;

    GhosttyTerminalScreen screen;
    TRY(ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &screen));
    m->alternate = screen == GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
    const GhosttyMode modes[] = {
        GHOSTTY_MODE_CURSOR_KEYS, GHOSTTY_MODE_BRACKETED_PASTE,
        GHOSTTY_MODE_MOUSE_EVENT_NORMAL, GHOSTTY_MODE_MOUSE_EVENT_BUTTON,
        GHOSTTY_MODE_MOUSE_EVENT_ANY, GHOSTTY_MODE_MOUSE_FORMAT_SGR,
        GHOSTTY_MODE_FOCUS_EVENT, GHOSTTY_MODE_MOUSE_ALTERNATE_SCROLL,
        GHOSTTY_MODE_MOUSE_FORMAT_SGR_PIXELS,
    };
    for (size_t i = 0; i < sizeof(modes) / sizeof(*modes); i++) {
        GhosttyTerminalModeConfig mode = { .mode = modes[i] };
        TRY(ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_MODE, &mode));
        m->modes[i] = mode.value;
    }
    return GHOSTTY_SUCCESS;
}

static void hold(GhosttyTerminal term, void *userdata, bool held) {
    (void)term;
    Vt *vt = userdata;
    // We are exactly at DECSET 2026, possibly midway through a PTY read.
    // The render state owns a complete copy, even while the parser advances.
    if (held) vt->held_result = capture(vt);
    vt->hold(vt->context, held);
}

void gladtermvt_free(Vt *vt) {
    ghostty_render_state_row_cells_free(vt->cells);
    ghostty_render_state_row_iterator_free(vt->rows);
    ghostty_render_state_free(vt->state);
    ghostty_terminal_free(vt->term);
    free(vt->text.ptr);
    free(vt);
}

GhosttyResult gladtermvt_resize(Vt *vt, uint16_t cols, uint16_t rows) {
    return ghostty_terminal_resize(vt->term, cols, rows, 9, 19);
}

static GhosttyResult init(Vt *vt, uint16_t cols, uint16_t rows, const GhosttyColorRgb colors[258]) {
    TRY(ghostty_terminal_new(NULL, &vt->term, cols, rows));
    TRY(ghostty_render_state_new(NULL, &vt->state));
    TRY(ghostty_render_state_row_iterator_new(NULL, &vt->rows));
    TRY(ghostty_render_state_row_cells_new(NULL, &vt->cells));
    GhosttyTerminal t = vt->term;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_USERDATA, vt));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_WRITE_PTY, reply));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SIZE, size_query));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_RENDER_HOLD, hold));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, colors));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, &colors[256]));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, &colors[257]));
    // Whole-page eviction can undershoot a line target by hundreds of
    // rows. Leave room for one extra viewport of history; the byte limit
    // still applies, and unusually narrow grids can lose a larger page.
    size_t lines = 2 * HISTORY, bytes = 10000000;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &lines));
    uint64_t no_images = 0;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT, &no_images));
    return gladtermvt_resize(vt, cols, rows);
}

GhosttyResult gladtermvt_new(Vt **out, uint16_t cols, uint16_t rows, const GhosttyColorRgb colors[258],
                         void *context, void (*write_pty)(void *, const uint8_t *, size_t),
                         void (*render_hold)(void *, bool)) {
    Vt *vt = calloc(1, sizeof(*vt));
    if (!vt) return GHOSTTY_OUT_OF_MEMORY;
    vt->context = context;
    vt->reply = write_pty;
    vt->hold = render_hold;
    GhosttyResult result = init(vt, cols, rows, colors);
    if (result != GHOSTTY_SUCCESS) gladtermvt_free(vt);
    else *out = vt;
    return result;
}

void gladtermvt_write(Vt *vt, const uint8_t *bytes, size_t len) {
    ghostty_terminal_vt_write(vt->term, bytes, len);
}

void gladtermvt_flush(Vt *vt) {
    GhosttyTerminalModeConfig sync = { .mode = GHOSTTY_MODE_SYNCHRONIZED_OUTPUT, .value = false };
    ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_MODE, &sync);
}

GhosttyResult gladtermvt_frame(Vt *vt, bool held, Meta *out) {
    if (held) {
        TRY(vt->held_result);
    } else {
        TRY(capture(vt));
    }
    *out = vt->meta;
    return ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR, &vt->rows);
}

GhosttyResult gladtermvt_row(Vt *vt, bool *wrap) {
    if (!ghostty_render_state_row_iterator_next(vt->rows)) return GHOSTTY_NO_VALUE;
    GhosttyRow row;
    TRY(ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_RAW, &row));
    TRY(ghostty_row_get(row, GHOSTTY_ROW_DATA_WRAP, wrap));
    return ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS, &vt->cells);
}

GhosttyResult gladtermvt_cell(Vt *vt, Cell *out) {
    GhosttyRenderStateRowCells cells = vt->cells;
    if (!ghostty_render_state_row_cells_next(cells)) return GHOSTTY_NO_VALUE;
    GhosttyCell raw;
    GhosttyCellWide wide;
    TRY(ghostty_render_state_row_cells_get(cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_RAW, &raw));
    TRY(ghostty_cell_get(raw, GHOSTTY_CELL_DATA_WIDE, &wide));
    out->width = wide == GHOSTTY_CELL_WIDE_WIDE ? 2 : wide == GHOSTTY_CELL_WIDE_NARROW;
    if (!out->width) return GHOSTTY_SUCCESS;

    GhosttyStyle style;
    TRY(ghostty_render_state_row_cells_get(cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE, &style));
    GhosttyStyleFlags flags = style.flags;
    out->style = (flags & (GHOSTTY_STYLE_FLAG_BOLD | GHOSTTY_STYLE_FLAG_ITALIC))
        | (GHOSTTY_STYLE_UNDERLINE(style) ? 4 : 0) | (flags & GHOSTTY_STYLE_FLAG_STRIKETHROUGH ? 8 : 0);

    GhosttyColorRgb fg, bg;
    GhosttyResult result = ghostty_render_state_row_cells_get(cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_FG_COLOR, &fg);
    if (result == GHOSTTY_NO_VALUE) fg = vt->fg;
    else TRY(result);
    result = ghostty_render_state_row_cells_get(cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_BG_COLOR, &bg);
    if (result == GHOSTTY_NO_VALUE) bg = vt->bg;
    else TRY(result);
    out->fg = flags & GHOSTTY_STYLE_FLAG_INVERSE ? bg : fg;
    out->bg = flags & GHOSTTY_STYLE_FLAG_INVERSE ? fg : bg;

    out->text = (GhosttyString){0};
    if (flags & GHOSTTY_STYLE_FLAG_INVISIBLE) return GHOSTTY_SUCCESS;
    GhosttyBuffer *buf = &vt->text;
    result = ghostty_render_state_row_cells_get(cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8, buf);
    if (result == GHOSTTY_OUT_OF_SPACE) {
        size_t cap = buf->len < 32 ? 32 : buf->len;
        uint8_t *ptr = realloc(buf->ptr, cap);
        if (!ptr) return GHOSTTY_OUT_OF_MEMORY;
        buf->ptr = ptr;
        buf->cap = cap;
        result = ghostty_render_state_row_cells_get(cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_UTF8, buf);
    }
    TRY(result);
    out->text = (GhosttyString){ .ptr = buf->ptr, .len = buf->len };
    return GHOSTTY_SUCCESS;
}
