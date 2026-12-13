// CPU-only Pango layout probe. No display, PTY, event loop or widget toolkit.
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <pango/pangocairo.h>

#define PX PANGO_SCALE
#define PREFIX "中文 e\u0301 https://example.org"
#define TAIL " tail שלום"
#define OBJECT "\uFFFC"
enum { ROWS = 30, SAMPLES = 301, BUTTON = 64 };

static void fill(PangoLayout *layout, int rich, int row, int frame) {
    char text[160];
    snprintf(text, sizeof(text), PREFIX "%s" TAIL "   row %02d   frame %04d",
             rich ? OBJECT : "", row, frame);
    pango_layout_set_text(layout, text, -1);
    PangoAttrList *list = NULL;
    if (rich) {
        const PangoRectangle shape = {0, -17 * PX, BUTTON * PX, 22 * PX};
        PangoAttribute *a = pango_attr_shape_new(&shape, &shape);
        a->start_index = strlen(PREFIX);
        a->end_index = strlen(PREFIX OBJECT);
        list = pango_attr_list_new();
        pango_attr_list_insert(list, a);
    }
    pango_layout_set_attributes(layout, list);
    if (list) pango_attr_list_unref(list);
}

static PangoRectangle pos(PangoLayout *layout, int byte) {
    PangoRectangle box;
    pango_layout_index_to_pos(layout, byte, &box);
    return box;
}

static int hit(PangoLayout *layout, int x, int y) {
    int index, trailing;
    if (!pango_layout_xy_to_index(layout, x, y, &index, &trailing)) return -1;
    return index;
}

static void probe(PangoLayout *layout) {
    fill(layout, 0, 0, 0);
    PangoRectangle before = pos(layout, strlen(PREFIX " "));
    fill(layout, 1, 0, 0);
    PangoRectangle button = pos(layout, strlen(PREFIX));
    PangoRectangle after = pos(layout, strlen(PREFIX OBJECT " "));
    assert(after.x == before.x + BUTTON * PX);
    assert(button.width == BUTTON * PX);
    assert(hit(layout, button.x + button.width / 2, button.y + button.height / 2)
           == (int)strlen(PREFIX));
    assert(hit(layout, -PX, 0) == -1);
    PangoRectangle rtl = pos(layout, strlen(PREFIX OBJECT " tail "));
    assert(rtl.width < 0);
    int wrap = after.x / PX;
    pango_layout_set_width(layout, wrap * PX);
    pango_layout_set_wrap(layout, PANGO_WRAP_WORD_CHAR);
    PangoRectangle moved = pos(layout, strlen(PREFIX OBJECT " "));
    assert(moved.y > after.y);
    printf("tail x %d -> %d px, object byte %zu, RTL width %d px, "
           "wrap width %d px moves tail y %d -> %d px\n",
           before.x/PX, after.x/PX, strlen(PREFIX), rtl.width/PX,
           wrap, after.y/PX, moved.y/PX);
    pango_layout_set_width(layout, -1);
}

static int compare(const void *a, const void *b) {
    gint64 x = *(const gint64 *)a, y = *(const gint64 *)b;
    return (x > y) - (x < y);
}

int main(void) {
    PangoFontMap *fonts = pango_cairo_font_map_get_default();
    PangoContext *context = pango_font_map_create_context(fonts);
    PangoFontDescription *font = pango_font_description_from_string("DejaVu Sans 16px");
    pango_context_set_font_description(context, font);
    pango_font_description_free(font);
    PangoLayout *lines[4][ROWS];
    for (int c = 0; c < 4; c++) {
        for (int y = 0; y < ROWS; y++) {
            lines[c][y] = pango_layout_new(context);
            fill(lines[c][y], c % 2, y, 0);
        }
    }
    probe(lines[1][0]);
    gint64 elapsed[4][SAMPLES];
    long checksum = 0;
    for (int frame = -20; frame < SAMPLES; frame++) {
        for (int k = 0; k < 4; k++) {
            const int c = (frame + k + 20) % 4;
            gint64 start = g_get_monotonic_time();
            for (int y = 0; y < ROWS; y++) {
                PangoLayout *l = lines[c][y];
                if (c < 2 || y == ROWS - 1) fill(l, c % 2, y, frame);
                int w, h;
                pango_layout_get_pixel_size(l, &w, &h);
                checksum += w + h;
            }
            if (frame >= 0) elapsed[c][frame] = g_get_monotonic_time() - start;
        }
    }
    for (int c = 0; c < 4; c++) {
        qsort(elapsed[c], SAMPLES, sizeof(gint64), compare);
        printf("%s %d dirty rows: p50 %" G_GINT64_FORMAT " us, p95 %" G_GINT64_FORMAT " us\n",
               c % 2 ? "inline" : "plain", c < 2 ? ROWS : 1,
               elapsed[c][SAMPLES/2], elapsed[c][SAMPLES * 95 / 100]);
        for (int y = 0; y < ROWS; y++) g_object_unref(lines[c][y]);
    }
    printf("Pango %s, checksum %ld\n", pango_version_string(), checksum);
    g_object_unref(context);
}
