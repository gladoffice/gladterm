// One fresh process per trial. All terminal operations run on the same thread.
#define _GNU_SOURCE
#include <ghostty/vt.h>
#include <assert.h>
#include <inttypes.h>
#include <sched.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define CHECK(f) do { GhosttyResult rc = (f); if (rc != GHOSTTY_SUCCESS) { \
    fprintf(stderr, "%s -> %d\n", #f, rc); exit(1); } } while (0)

static uint64_t ns(clockid_t clock) {
    struct timespec ts;
    clock_gettime(clock, &ts);
    return ts.tv_sec * UINT64_C(1000000000) + ts.tv_nsec;
}

struct timing {
    uint64_t wall, cpu;
};

static struct timing start_time(void) {
    return (struct timing){ns(CLOCK_MONOTONIC), ns(CLOCK_THREAD_CPUTIME_ID)};
}

static struct timing elapsed(struct timing start) {
    return (struct timing){ns(CLOCK_MONOTONIC) - start.wall,
                           ns(CLOCK_THREAD_CPUTIME_ID) - start.cpu};
}

static void emit_time(const char *label, struct timing t) {
    printf("\"%s_us\":%.3f,\"%s_cpu_us\":%.3f,", label, t.wall / 1e3, label, t.cpu / 1e3);
}

static int pss(void) {
    FILE *f = fopen("/proc/self/smaps_rollup", "r");
    assert(f);
    char line[256];
    int kib = -1;
    while (fgets(line, sizeof line, f))
        if (sscanf(line, "Pss: %d", &kib) == 1) break;
    fclose(f);
    assert(kib >= 0);
    return kib;
}

static int mhz(void) {
    char path[128];
    snprintf(path, sizeof path, "/sys/devices/system/cpu/cpu%d/cpufreq/scaling_cur_freq", sched_getcpu());
    FILE *f = fopen(path, "r");
    if (!f) return 0;
    int khz;
    int n = fscanf(f, "%d", &khz);
    fclose(f);
    return n == 1 ? khz / 1000 : 0;
}

static GhosttyTerminalScrollbar bar(GhosttyTerminal t) {
    GhosttyTerminalScrollbar b;
    CHECK(ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_SCROLLBAR, &b));
    return b;
}

static uint64_t activity(GhosttyTerminal t) {
    uint64_t token;
    CHECK(ghostty_terminal_compression_activity(t, &token));
    return token;
}

static void memory(GhosttyTerminal t, const char *label) {
    GhosttyTerminalMemoryUsage m = GHOSTTY_INIT_SIZED(GhosttyTerminalMemoryUsage);
    CHECK(ghostty_terminal_get(t, GHOSTTY_TERMINAL_DATA_MEMORY_USAGE, &m));
    assert(m.compression_supported);
    printf("\"%s\":{\"pss_kib\":%d,\"pages\":%" PRIu64 ",\"virtual\":%" PRIu64
           ",\"resident\":%" PRIu64 ",\"compressed_pages\":%" PRIu64 ",\"compressed\":%" PRIu64 "},",
           label, pss(), m.primary_pages, m.primary_virtual_bytes, m.primary_resident_bytes,
           m.primary_compressed_pages, m.primary_compressed_bytes);
}

static void compress_history(GhosttyTerminal t, const char *mode) {
    GhosttyTerminalCompressionMode method =
        !strcmp(mode, "step") ? GHOSTTY_TERMINAL_COMPRESSION_MODE_INCREMENTAL
                              : GHOSTTY_TERMINAL_COMPRESSION_MODE_FULL;
    unsigned count = 0;
    struct timing total = {0}, longest = {0};
    if (strcmp(mode, "none")) {
        GhosttyTerminalCompressionResult result;
        do {
            struct timing start = start_time();
            CHECK(ghostty_terminal_compress(t, method, &result));
            struct timing t_call = elapsed(start);
            if (t_call.wall > longest.wall) longest.wall = t_call.wall;
            if (t_call.cpu > longest.cpu) longest.cpu = t_call.cpu;
            total.wall += t_call.wall;
            total.cpu += t_call.cpu;
            count++;
        } while (result == GHOSTTY_TERMINAL_COMPRESSION_RESULT_PENDING);
        assert(result == GHOSTTY_TERMINAL_COMPRESSION_RESULT_COMPLETE);
    }
    printf("\"calls\":%u,", count);
    emit_time("sum", total);
    emit_time("max", longest);
}

static void scroll_to(GhosttyTerminal t, GhosttyRenderState state, size_t offset, const char *label) {
    GhosttyTerminalScrollViewport target = {.tag = GHOSTTY_TERMINAL_SCROLL_VIEWPORT_ROW,
                                            .value.row = offset};
    struct timing start = start_time();
    ghostty_terminal_scroll_viewport(t, target);
    CHECK(ghostty_render_state_update(state, t));
    struct timing t_call = elapsed(start);
    assert(bar(t).offset == offset);
    if (label) emit_time(label, t_call);
}

// VT preserves per-cell styling and physical line breaks. Export last so the
// verification traversal cannot pre-fault any pages in the timed operations.
static void dump(GhosttyTerminal t, const char *path) {
    GhosttyFormatter fmt;
    GhosttyFormatterFormat vt = GHOSTTY_FORMATTER_FORMAT_VT;
    bool trim = false;
    CHECK(ghostty_formatter_terminal_new(NULL, &fmt, t));
    CHECK(ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_EMIT, &vt));
    CHECK(ghostty_formatter_set(fmt, GHOSTTY_FORMATTER_OPT_TRIM, &trim));
    size_t len;
    uint8_t *bytes;
    CHECK(ghostty_formatter_format_alloc(fmt, NULL, &bytes, &len));
    FILE *f = fopen(path, "wb");
    assert(f);
    if (fwrite(bytes, 1, len, f) != len || fclose(f)) exit(1);
    ghostty_free(NULL, bytes, len);
    ghostty_formatter_free(fmt);
}

int main(int argc, char **argv) {
    if (argc != 5) return 2;
    const char *policy = argv[1], *mode = argv[2], *operation = argv[3];
    bool deep = !strcmp(policy, "deep");
    size_t lines = deep ? SIZE_MAX : 2000, bytes = deep ? SIZE_MAX : 10000000;
    GhosttyTerminal t;
    GhosttyRenderState state;
    CHECK(ghostty_terminal_new(NULL, &t, 100, 40));
    CHECK(ghostty_render_state_new(NULL, &state));
    CHECK(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_BYTES, &bytes));
    CHECK(ghostty_terminal_set(t, GHOSTTY_TERMINAL_OPT_SCROLLBACK_MAX_LINES, &lines));
    for (unsigned i = 0; i < 12000; i++) {
        char row[256];
        int n = snprintf(row, sizeof row, "R%05u \033[38;2;%u;%u;%um中文 é 🙂 编译日志 "
                         "\033[0m\033[1mworker-%02u\033[0m verified src/session.rs "
                         "elapsed=%05u ms, exit code=0\r\n",
                         i, i % 256, i * 7 % 256, i * 31 % 256, i % 50, (i * 13) % 10000);
        assert(n > 0 && (size_t)n < sizeof row);
        ghostty_terminal_vt_write(t, (uint8_t *)row, n);
    }
    CHECK(ghostty_render_state_update(state, t));
    GhosttyTerminalScrollbar b = bar(t);
    assert(b.total - b.len == b.offset);
    if (deep) assert(b.total == 12001);
    printf("{\"version\":\"%s\",\"history\":%" PRIu64 ",\"mhz\":%d,",
           ghostty_version(), b.offset, mhz());
    memory(t, "before");
    uint64_t token = activity(t);
    compress_history(t, mode);
    assert(activity(t) == token);
    memory(t, "idle");
    if (!strcmp(operation, "scroll")) {
        size_t first = deep || b.offset <= 1000 ? 0 : b.offset - 1000;
        scroll_to(t, state, first, "first");
        memory(t, "opened");
        scroll_to(t, state, b.offset, NULL);
        scroll_to(t, state, first, "repeat");
    } else {
        struct timing start = start_time();
        CHECK(ghostty_terminal_resize(t, 71, 40, 9, 19));
        CHECK(ghostty_render_state_update(state, t));
        emit_time("resize", elapsed(start));
        memory(t, "opened");
    }
    printf("\"activity_changed\":%d,\"final_rows\":%" PRIu64 "}\n",
           token != activity(t), bar(t).total);
    dump(t, argv[4]);
    ghostty_render_state_free(state);
    ghostty_terminal_free(t);
}
