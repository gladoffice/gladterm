// C owns the libghostty handles and all borrowed row and cell iterators. Only
// plain values cross into Rust. Info is also in src/ghostty.rs and Cell in
// src/screen/vt.rs, and all check the same numbers. Column widths come from libghostty, never from UTF-8.
#include <ghostty/vt.h>
#include <stddef.h>
#include <stdlib.h>

#define TRY(call) do { GhosttyResult r = (call); if (r != GHOSTTY_SUCCESS) return r; } while (0)
enum { HISTORY = 4000 };

typedef struct {
    // Rows above the screen, and how many of them the view is scrolled up.
    // The library keeps more rows than a user can reach.
    size_t history, offset;
    uint16_t cols, rows, x, y;
    bool alternate, wrap;
} Info;

typedef struct {
    // The upper byte of a color is its GhosttyStyleColorTag.
    uint32_t ch, fg, bg, under, mark;
    uint16_t marks, style, link;
    uint8_t width, reserved;
} Cell;

#define AT(type, field, offset) _Static_assert(offsetof(type, field) == offset, #type "." #field)
_Static_assert(sizeof(Info) == 32 && sizeof(Cell) == 28, "size");
AT(Info, offset, 8); AT(Info, cols, 16); AT(Info, rows, 18); AT(Info, x, 20); AT(Info, y, 22);
AT(Info, alternate, 24); AT(Info, wrap, 25);
AT(Cell, fg, 4); AT(Cell, bg, 8); AT(Cell, under, 12); AT(Cell, mark, 16); AT(Cell, marks, 20);
AT(Cell, style, 22); AT(Cell, link, 24); AT(Cell, width, 26);

typedef struct {
    GhosttyTerminal term;
    // Rebuilt from the terminal on demand. An idle terminal has none.
    GhosttyRenderState state;
    GhosttyRenderStateRowIterator rows;
    GhosttyRenderStateRowCells cells;
    uint32_t *marks;
    size_t marks_len, marks_cap;
    // The compression activity after the last compression.
    uint64_t packed;
    void *context;
    void (*reply)(void *, const uint8_t *, size_t);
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

static GhosttyTerminalScrollbar scrollbar(Vt *vt) {
    GhosttyTerminalScrollbar bar = {0};
    ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_SCROLLBAR, &bar);
    return bar;
}

void gladtermvt_info(Vt *vt, Info *out) {
    GhosttyTerminal t = vt->term;
    GhosttyTerminalScreen screen = GHOSTTY_TERMINAL_SCREEN_PRIMARY;
    GhosttyTerminalScrollbar bar = scrollbar(vt);
    out->history = bar.total - bar.len;
    out->offset = out->history - bar.offset;
    ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_COLS, &out->cols);
    ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_ROWS, &out->rows);
    ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_CURSOR_X, &out->x);
    ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_CURSOR_Y, &out->y);
    ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_CURSOR_PENDING_WRAP, &out->wrap);
    ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_ACTIVE_SCREEN, &screen);
    out->alternate = screen == GHOSTTY_TERMINAL_SCREEN_ALTERNATE;
}

// Put the first row of the view this far above the screen.
void gladtermvt_view(Vt *vt, size_t offset) {
    GhosttyTerminalScrollbar bar = scrollbar(vt);
    size_t history = bar.total - bar.len;
    GhosttyTerminalScrollViewport target = { .tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_BOTTOM };
    if (offset > history) offset = history;
    if (offset > 0) {
        target.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW;
        target.value.row = history - offset;
    }
    ghostty_terminal_scroll_viewport(vt->term, target);
}

GhosttyResult gladtermvt_clear_history(Vt *vt) {
    // A zero byte limit erases retained rows without touching the VT parser.
    size_t bytes, zero = 0;
    TRY(ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_BYTES, &bytes));
    TRY(ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &zero));
    return ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes);
}

// Whole pages leave a full history. One page of 80 columns has about 570 rows,
// and a narrow page many more. Keep one page beyond the rows that count.
static size_t history_limit(uint16_t cols) {
    return HISTORY + 400000 / (8 + 8 * (size_t)cols);
}

static GhosttyResult limit_history(Vt *vt, size_t lines) {
    return ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &lines);
}

GhosttyResult gladtermvt_resize(Vt *vt, uint16_t cols, uint16_t rows) {
    size_t before = 0, after = history_limit(cols);
    // A new terminal has no limit yet.
    ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_SCROLLBACK_MAX_LINES, &before);
    // The library also applies the limit at the end of a resize. Both the rows
    // before and those after it must fit.
    if (after > before) TRY(limit_history(vt, after));
    TRY(ghostty_terminal_resize(vt->term, cols, rows, 9, 19));
    return limit_history(vt, after);
}

static void free_view(Vt *vt) {
    ghostty_render_state_row_cells_free(vt->cells);
    ghostty_render_state_row_iterator_free(vt->rows);
    ghostty_render_state_free(vt->state);
    free(vt->marks);
    vt->cells = NULL;
    vt->rows = NULL;
    vt->state = NULL;
    vt->marks = NULL;
    vt->marks_len = vt->marks_cap = 0;
}

void gladtermvt_free(Vt *vt) {
    free_view(vt);
    ghostty_terminal_free(vt->term);
    free(vt);
}

static GhosttyResult init(Vt *vt, uint16_t cols, uint16_t rows, const GhosttyColorRgb colors[258]) {
    TRY(ghostty_terminal_new(NULL, &vt->term, cols, rows));
    GhosttyTerminal t = vt->term;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_USERDATA, vt));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_WRITE_PTY, reply));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SIZE, size_query));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, colors));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, &colors[256]));
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, &colors[257]));
    // No program can ask for a hollow block, so it means "not chosen".
    GhosttyCursorStyle cursor = GHOSTTY_CURSOR_STYLE_BLOCK_HOLLOW;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_DEFAULT_CURSOR_STYLE, &cursor));
    // Enough for all rows of the widest grid. Rows with many colors need more.
    size_t bytes = 32000000;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes));
    // The code for all engines keeps the pictures.
    uint64_t no_images = 0;
    TRY(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_KITTY_IMAGE_STORAGE_LIMIT, &no_images));
    return gladtermvt_resize(vt, cols, rows);
}

GhosttyResult gladtermvt_new(Vt **out, uint16_t cols, uint16_t rows, const GhosttyColorRgb colors[258],
                         void *context, void (*write_pty)(void *, const uint8_t *, size_t)) {
    Vt *vt = calloc(1, sizeof(*vt));
    if (!vt) return GHOSTTY_OUT_OF_MEMORY;
    vt->context = context;
    vt->reply = write_pty;
    GhosttyResult result = init(vt, cols, rows, colors);
    if (result != GHOSTTY_SUCCESS) gladtermvt_free(vt);
    else *out = vt;
    return result;
}

void gladtermvt_write(Vt *vt, const uint8_t *bytes, size_t len) {
    ghostty_terminal_vt_write(vt->term, bytes, len);
}

bool gladtermvt_mode(Vt *vt, uint16_t number, bool ansi) {
    GhosttyTerminalModeConfig mode = { .mode = ghostty_mode_new(number, ansi) };
    return ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_MODE, &mode) == GHOSTTY_SUCCESS && mode.value;
}

void gladtermvt_set_mode(Vt *vt, uint16_t number, bool ansi, bool value) {
    GhosttyTerminalModeConfig mode = { .mode = ghostty_mode_new(number, ansi), .value = value };
    ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_MODE, &mode);
}

uint8_t gladtermvt_keyboard(Vt *vt) {
    uint8_t flags = 0;
    ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_KITTY_KEYBOARD_FLAGS, &flags);
    return flags;
}

// References follow a row while text scrolls and a resize moves it.
static GhosttyPoint point(GhosttyPointTag tag, uint32_t y, uint16_t x) {
    return (GhosttyPoint){ .tag = tag, .value = { .coordinate = { .x = x, .y = y } } };
}

GhosttyTrackedGridRef gladtermvt_track(Vt *vt, uint16_t y) {
    GhosttyTrackedGridRef ref = NULL;
    ghostty_terminal_grid_ref_track(vt->term, point(GHOSTTY_POINT_TAG_ACTIVE, y, 0), &ref);
    return ref;
}

void gladtermvt_track_again(Vt *vt, GhosttyTrackedGridRef ref, uint16_t y) {
    if (ref) ghostty_tracked_grid_ref_set(ref, vt->term, point(GHOSTTY_POINT_TAG_ACTIVE, y, 0));
}

// The row counted from the oldest one, or -1.
int64_t gladtermvt_tracked(GhosttyTrackedGridRef ref) {
    GhosttyPointCoordinate at;
    if (!ref || ghostty_tracked_grid_ref_point(ref, GHOSTTY_POINT_TAG_SCREEN, &at) != GHOSTTY_SUCCESS) return -1;
    return at.y;
}

void gladtermvt_untrack(GhosttyTrackedGridRef ref) {
    ghostty_tracked_grid_ref_free(ref);
}

bool gladtermvt_wraps(Vt *vt, uint32_t row) {
    GhosttyGridRef ref = {0};
    GhosttyRow raw;
    bool wrap = false;
    if (ghostty_terminal_grid_ref(vt->term, point(GHOSTTY_POINT_TAG_SCREEN, row, 0), &ref) == GHOSTTY_SUCCESS &&
        ghostty_grid_ref_row(&ref, &raw) == GHOSTTY_SUCCESS)
        ghostty_row_get(raw, GHOSTTY_ROW_DATA_WRAP, &wrap);
    return wrap;
}

// Start reading the rows of the view.
GhosttyResult gladtermvt_read(Vt *vt) {
    if (!vt->state) TRY(ghostty_render_state_new(NULL, &vt->state));
    if (!vt->rows) TRY(ghostty_render_state_row_iterator_new(NULL, &vt->rows));
    if (!vt->cells) TRY(ghostty_render_state_row_cells_new(NULL, &vt->cells));
    TRY(ghostty_render_state_update(vt->state, vt->term));
    return ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_ROW_ITERATOR, &vt->rows);
}

static uint32_t color(GhosttyStyleColor c) {
    if (c.tag == GHOSTTY_STYLE_COLOR_PALETTE) return 1u << 24 | c.value.palette;
    if (c.tag != GHOSTTY_STYLE_COLOR_RGB) return 0;
    return 2u << 24 | (uint32_t)c.value.rgb.r << 16 | (uint32_t)c.value.rgb.g << 8 | c.value.rgb.b;
}

static void apply(Cell *cell, GhosttyStyle style) {
    cell->fg = color(style.fg_color);
    cell->bg = color(style.bg_color);
    cell->under = color(style.underline_color);
    cell->style = style.flags;
}

// The combining marks of the selected cell, behind those of earlier cells.
static GhosttyResult read_marks(Vt *vt, Cell *cell) {
    uint32_t count;
    TRY(ghostty_render_state_row_cells_get(vt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_LEN, &count));
    if (count < 2) return GHOSTTY_SUCCESS;
    if (vt->marks_len + count > vt->marks_cap) {
        size_t cap = 2 * (vt->marks_len + count);
        uint32_t *marks = realloc(vt->marks, cap * sizeof(*marks));
        if (!marks) return GHOSTTY_OUT_OF_MEMORY;
        vt->marks = marks;
        vt->marks_cap = cap;
    }
    GhosttyCodepointBuffer text = { .ptr = vt->marks + vt->marks_len, .cap = count };
    TRY(ghostty_render_state_row_cells_get(vt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_GRAPHEMES_BUF, &text));
    // The character itself comes first.
    cell->mark = vt->marks_len + 1;
    cell->marks = count - 1 > UINT16_MAX ? UINT16_MAX : count - 1;
    vt->marks_len += count;
    return GHOSTTY_SUCCESS;
}

GhosttyResult gladtermvt_skip_row(Vt *vt) {
    return ghostty_render_state_row_iterator_next(vt->rows) ? GHOSTTY_SUCCESS : GHOSTTY_NO_VALUE;
}

// Read the next row. A link only says that there is one.
GhosttyResult gladtermvt_row(Vt *vt, Cell *out, uint16_t cols, bool *wrap, const uint32_t **marks, size_t *len) {
    if (!ghostty_render_state_row_iterator_next(vt->rows)) return GHOSTTY_NO_VALUE;
    GhosttyRow row;
    GhosttyCellsView raw;
    TRY(ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_RAW, &row));
    TRY(ghostty_row_get(row, GHOSTTY_ROW_DATA_WRAP, wrap));
    TRY(ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS_RAW, &raw));
    TRY(ghostty_render_state_row_get(vt->rows, GHOSTTY_RENDER_STATE_ROW_DATA_CELLS, &vt->cells));
    vt->marks_len = 0;
    for (uint16_t x = 0; x < cols; x++) {
        Cell *cell = &out[x];
        *cell = (Cell){ .width = 1 };
        // Most cells are empty.
        if (x >= raw.len || !raw.ptr[x]) continue;
        GhosttyCell value = raw.ptr[x];
        GhosttyCellWide wide;
        GhosttyCellContentTag tag;
        bool styled, link;
        TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_CODEPOINT, &cell->ch));
        TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_CONTENT_TAG, &tag));
        TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_WIDE, &wide));
        TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_HAS_STYLING, &styled));
        TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_HAS_HYPERLINK, &link));
        cell->width = wide == GHOSTTY_CELL_WIDE_WIDE ? 2 : wide == GHOSTTY_CELL_WIDE_NARROW;
        cell->link = link;
        bool grapheme = tag == GHOSTTY_CELL_CONTENT_CODEPOINT_GRAPHEME;
        if (styled || grapheme) TRY(ghostty_render_state_row_cells_select(vt->cells, x));
        if (styled) {
            GhosttyStyle style;
            TRY(ghostty_render_state_row_cells_get(vt->cells, GHOSTTY_RENDER_STATE_ROW_CELLS_DATA_STYLE, &style));
            apply(cell, style);
        }
        if (grapheme) TRY(read_marks(vt, cell));
        // Erased cells keep only their background.
        if (tag == GHOSTTY_CELL_CONTENT_BG_COLOR_PALETTE) {
            GhosttyColorPaletteIndex index;
            TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_COLOR_PALETTE, &index));
            cell->bg = 1u << 24 | index;
        } else if (tag == GHOSTTY_CELL_CONTENT_BG_COLOR_RGB) {
            GhosttyColorRgb c;
            TRY(ghostty_cell_get(value, GHOSTTY_CELL_DATA_COLOR_RGB, &c));
            cell->bg = 2u << 24 | (uint32_t)c.r << 16 | (uint32_t)c.g << 8 | c.b;
        }
    }
    *marks = vt->marks;
    *len = vt->marks_len;
    return GHOSTTY_SUCCESS;
}

// The address of a link in the view. Returns the length that it needs.
size_t gladtermvt_link(Vt *vt, uint16_t x, uint16_t y, uint8_t *out, size_t len) {
    GhosttyGridRef ref = {0};
    size_t needed = 0;
    if (ghostty_terminal_grid_ref(vt->term, point(GHOSTTY_POINT_TAG_VIEWPORT, y, x), &ref) == GHOSTTY_SUCCESS)
        ghostty_grid_ref_hyperlink_uri(&ref, out, len, &needed);
    return needed;
}

// The style for the next text.
void gladtermvt_pen(Vt *vt, Cell *out) {
    GhosttyStyle style = {0};
    ghostty_terminal_get(vt->term, GHOSTTY_TERMINAL_DATA_CURSOR_SGR_STYLE, &style);
    *out = (Cell){0};
    apply(out, style);
}

// A GhosttyCursorStyle.
int32_t gladtermvt_cursor(Vt *vt) {
    GhosttyCursorStyle style = GHOSTTY_CURSOR_STYLE_BLOCK_HOLLOW;
    if (gladtermvt_read(vt) == GHOSTTY_SUCCESS)
        ghostty_render_state_get(vt->state, GHOSTTY_RENDER_STATE_DATA_CURSOR_VISUAL_STYLE, &style);
    return style;
}

// The colors that programs replaced. The library does not tell them from the
// defaults, but only the others follow a change of the defaults.
void gladtermvt_colors(Vt *vt, const GhosttyColorRgb defaults[258], GhosttyColorRgb out[259], bool set[259]) {
    GhosttyTerminal t = vt->term;
    GhosttyColorRgb other[258];
    for (size_t i = 0; i < 258; i++)
        other[i] = (GhosttyColorRgb){ ~defaults[i].r, ~defaults[i].g, ~defaults[i].b };
    for (size_t i = 0; i < 259; i++) set[i] = false;
    for (int turn = 0; turn < 2; turn++) {
        const GhosttyColorRgb *colors = turn ? defaults : other;
        GhosttyColorRgb now[258];
        ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_PALETTE, colors);
        ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_FOREGROUND, &colors[256]);
        ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_COLOR_BACKGROUND, &colors[257]);
        ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_COLOR_PALETTE, now);
        ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_COLOR_FOREGROUND, &now[256]);
        ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_COLOR_BACKGROUND, &now[257]);
        for (size_t i = 0; i < 258; i++) {
            if (now[i].r != colors[i].r || now[i].g != colors[i].g || now[i].b != colors[i].b) {
                set[i] = true;
                out[i] = now[i];
            }
        }
    }
    set[258] = ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_COLOR_CURSOR, &out[258]) == GHOSTTY_SUCCESS;
}

// Nobody has used the terminal for a while.
bool gladtermvt_compact(Vt *vt) {
    uint64_t activity;
    GhosttyTerminalCompressionResult result = GHOSTTY_TERMINAL_COMPRESSION_RESULT_PENDING;
    // The activity only counts changes of the history, but every frame reads the screen.
    bool freed = vt->state != NULL;
    free_view(vt);
    if (ghostty_terminal_compression_activity(vt->term, &activity) != GHOSTTY_SUCCESS || activity == vt->packed)
        return freed;
    // One step is about one page, and a full history has fewer than this.
    for (int i = 0; i < 1024 && result == GHOSTTY_TERMINAL_COMPRESSION_RESULT_PENDING; i++)
        if (ghostty_terminal_compress(vt->term, GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL, &result) != GHOSTTY_SUCCESS) break;
    ghostty_terminal_compression_activity(vt->term, &vt->packed);
    return true;
}
