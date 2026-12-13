// Isolate the render state's retained storage from terminal history.
// Run each mode in its own process. Neither mode creates a GUI or PTY.
#include "../../native/ghostty.c"
#include <assert.h>
#include <malloc.h>
#include <stdio.h>
#include <string.h>

enum { COUNT = 8, COLS = 400, ROWS = 200 };
static Vt *terms[COUNT];

static void on_hold(void *context, bool held) {
    *(bool *)context = held;
}

static void sample(const char *phase) {
    size_t grid = 0;
    for (size_t i = 0; i < COUNT; i++) {
        if (!terms[i]) continue;
        GhosttyTerminalMemoryUsage m = GHOSTTY_INIT_SIZED(GhosttyTerminalMemoryUsage);
        assert(!ghostty_terminal_get(terms[i]->term, GHOSTTY_TERMINAL_DATA_MEMORY_USAGE, &m));
        grid += m.primary_resident_bytes + m.alternate_resident_bytes;
        size_t history;
        assert(!ghostty_terminal_get(terms[i]->term, GHOSTTY_TERMINAL_DATA_SCROLLBACK_ROWS, &history));
        assert(history == 0);
    }
    FILE *f = fopen("/proc/self/smaps_rollup", "r");
    assert(f);
    char line[256];
    size_t pss = 0;
    while (fgets(line, sizeof(line), f)) {
        if (sscanf(line, "Pss: %zu", &pss) == 1) break;
    }
    fclose(f);
    assert(pss);
    struct mallinfo2 mi = mallinfo2();
    printf("%-17s %7zu KiB PSS  %7zu KiB terminal pages  %7zu KiB glibc allocated\n",
           phase, pss, grid / 1024, (mi.uordblks + mi.hblkhd) / 1024);
}

static void check_visible(Vt *vt, uint16_t cols, uint16_t rows, uint8_t expected) {
    Meta m;
    assert(!gladtermvt_frame(vt, false, &m));
    assert(m.cols == cols && m.rows == rows);
    bool wrap;
    Cell c;
    assert(!gladtermvt_row(vt, &wrap) && !gladtermvt_cell(vt, &c));
    assert(c.width == 1 && c.text.len == 1 && c.text.ptr[0] == expected);
}

int main(int argc, char **argv) {
    assert(argc == 2);
    bool visible = strcmp(argv[1], "visible") == 0;
    bool synced = strcmp(argv[1], "sync") == 0;
    bool held = false;
    assert(visible || synced || !strcmp(argv[1], "hidden"));
    puts(argv[1]);
    GhosttyColorRgb colors[258] = {0};
    uint8_t text[COLS * ROWS];
    memset(text, 'x', sizeof(text));
    size_t no_history = 0;
    for (size_t i = 0; i < COUNT; i++) {
        Vt *vt;
        assert(!gladtermvt_new(&vt, 80, 24, colors, &held, NULL, on_hold));
        assert(!ghostty_terminal_set(vt->term, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &no_history));
        terms[i] = vt;
        gladtermvt_write(vt, (const uint8_t *)"s", 1);
        check_visible(vt, 80, 24, 's');
    }
    sample("small");
    for (size_t i = 0; i < COUNT; i++) {
        Vt *vt = terms[i];
        assert(!gladtermvt_resize(vt, COLS, ROWS));
        const uint8_t prefix[] = "\x1b[H\x1b[1;34m";
        gladtermvt_write(vt, prefix, sizeof(prefix) - 1);
        gladtermvt_write(vt, text, sizeof(text));
        if (visible) check_visible(vt, COLS, ROWS, 'x');
        if (synced) {
            const uint8_t start[] = "\x1b[?2026h", end[] = "\x1b[?2026l";
            gladtermvt_write(vt, start, sizeof(start) - 1);
            assert(held && vt->held_result == GHOSTTY_SUCCESS);
            gladtermvt_write(vt, end, sizeof(end) - 1);
            assert(!held);
        }
    }
    sample("large");
    for (size_t i = 0; i < COUNT; i++) {
        Vt *vt = terms[i];
        const uint8_t clear[] = "\x1b[0m\x1b[2J\x1b[H";
        gladtermvt_write(vt, clear, sizeof(clear) - 1);
        assert(!gladtermvt_resize(vt, 80, 24));
        gladtermvt_write(vt, (const uint8_t *)"z", 1);
        check_visible(vt, 80, 24, 'z');
    }
    sample("small again");
    malloc_trim(0);
    sample("trim");
    for (size_t i = 0; i < COUNT; i++) {
        Vt *vt = terms[i];
        ghostty_render_state_free(vt->state);
        assert(!ghostty_render_state_new(NULL, &vt->state));
        check_visible(vt, 80, 24, 'z');
    }
    sample("new renderer");
    malloc_trim(0);
    sample("trim after reset");
    for (size_t i = 0; i < COUNT; i++) {
        gladtermvt_free(terms[i]);
        terms[i] = NULL;
    }
    sample("closed");
    malloc_trim(0);
    sample("trim after close");
}
