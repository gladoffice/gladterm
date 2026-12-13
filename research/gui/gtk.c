// Independent GTK 3 reference. Runs on the isolated X11 server used by run.py.
#include <gtk/gtk.h>
#include <stdio.h>
#include <stdlib.h>
#include <sys/times.h>
#include <string.h>

enum { ROWS = 24, WARMUP = 10, SAMPLES = 60 };
static GtkWidget *labels[ROWS], *run, *copy, *suffix;
static gboolean running, use_inline;
static gint64 stamps[WARMUP + SAMPLES + 1];

static void memory(const char *label) {
    FILE *f = fopen("/proc/self/smaps_rollup", "r");
    char line[256];
    while (fgets(line, sizeof line, f))
        if (g_str_has_prefix(line, "Pss:"))
            printf("%s %s", label, line);
    fclose(f);
}

static void shape(void) {
    const char *samples[] = {"ABx", "A中x", "Ae\u0301x", "A🙂x", "A👩‍💻x"};
    const int columns[] = {2, 3, 2, 3, 3};
    PangoLayout *l = gtk_widget_create_pango_layout(suffix, "A");
    int width;
    pango_layout_get_size(l, &width, NULL);
    for (size_t i = 0; i < G_N_ELEMENTS(samples); i++) {
        PangoRectangle pos;
        pango_layout_set_text(l, samples[i], -1);
        pango_layout_index_to_pos(l, (int)strlen(samples[i]) - 1, &pos);
        printf("%s expected=%.3f natural=%.3f\n", samples[i],
               (double)columns[i] * width / PANGO_SCALE, (double)pos.x / PANGO_SCALE);
    }
    g_object_unref(l);
}

static void layout(void) {
    GtkAllocation a, b;
    gtk_widget_get_allocation(run, &a);
    gtk_widget_get_allocation(suffix, &b);
    printf("layout running=%s click=%d,%d suffix=%d\n", running ? "true" : "false",
           a.x + a.width / 2, a.y + a.height / 2, b.x);
    if (copy && !running) {
        gtk_widget_get_allocation(copy, &a);
        printf("copy=%d,%d\n", a.x + a.width / 2, a.y + a.height / 2);
    }
}

static void redraw(int frame) {
    for (int i = 0; i < ROWS; i++) {
        char text[81];
        snprintf(text, sizeof text, "%04d | %02d | https://example.org/%02d / "
                 "---------------------------------------done", frame, i, i);
        g_assert(strlen(text) == 80);
        if (use_inline)
            text[34] = 0;
        gtk_label_set_text(GTK_LABEL(labels[i]), text);
    }
}

static int compare(const void *a, const void *b) {
    return (*(const gint64 *)a > *(const gint64 *)b) - (*(const gint64 *)a < *(const gint64 *)b);
}

static long cpu_ticks(void) {
    struct tms t;
    times(&t);
    return t.tms_utime + t.tms_stime;
}

static gboolean tick(GtkWidget *widget, GdkFrameClock *clock, gpointer unused) {
    static int frame;
    stamps[frame] = g_get_monotonic_time();
    if (frame == 1)
        layout();
    static long cpu;
    if (frame == WARMUP)
        cpu = cpu_ticks();
    if (frame == WARMUP + SAMPLES) {
        printf("ticks=%ld\n", cpu_ticks() - cpu);
        gint64 intervals[SAMPLES];
        for (int i = 0; i < SAMPLES; i++)
            intervals[i] = stamps[WARMUP + i + 1] - stamps[WARMUP + i];
        qsort(intervals, SAMPLES, sizeof(gint64), compare);
        printf("interval_us p50=%ld p95=%ld\n", (long)intervals[SAMPLES / 2 - 1],
               (long)intervals[SAMPLES * 95 / 100 - 1]);
        memory("end");
        gtk_main_quit();
        return G_SOURCE_REMOVE;
    }
    redraw(frame++);
    return G_SOURCE_CONTINUE;
}

static void start(GtkButton *button, gpointer unused) {
    running = TRUE;
    gtk_button_set_label(button, "Measuring frames");
    gtk_widget_add_tick_callback(GTK_WIDGET(button), tick, NULL, NULL);
}

static void copy_link(GtkButton *button, gpointer data) {
    char text[32];
    snprintf(text, sizeof text, "https://example.org/%02d", GPOINTER_TO_INT(data));
    gtk_clipboard_set_text(gtk_clipboard_get(GDK_SELECTION_CLIPBOARD), text, -1);
}

static gboolean ready(gpointer unused) {
    shape();
    layout();
    memory("ready");
    return G_SOURCE_REMOVE;
}

static void pack(GtkWidget *box, GtkWidget *child) {
    gtk_box_pack_start(GTK_BOX(box), child, FALSE, FALSE, 0);
}

int main(int argc, char **argv) {
    setvbuf(stdout, NULL, _IOLBF, 0);
    gtk_init(&argc, &argv);
    use_inline = !strcmp(argv[1], "inline");
    GtkCssProvider *style = gtk_css_provider_new();
    gtk_css_provider_load_from_data(style,
        "* { font: 16px 'DejaVu Sans Mono'; color: #eeeef1; }"
        "window { background: #1d212a; }"
        "button { background: #364250; padding: 0 8px; border: 0; min-height: 20px; }", -1, NULL);
    gtk_style_context_add_provider_for_screen(gdk_screen_get_default(), GTK_STYLE_PROVIDER(style),
                                               GTK_STYLE_PROVIDER_PRIORITY_APPLICATION);
    GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_default_size(GTK_WINDOW(window), 980, 640);
    gtk_container_set_border_width(GTK_CONTAINER(window), 16);
    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_container_add(GTK_CONTAINER(window), box);
    GtkWidget *header = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 12);
    gtk_widget_set_size_request(header, -1, 36);
    pack(box, header);
    pack(header, gtk_label_new("https://example.org"));
    run = gtk_button_new_with_label("Run");
    g_signal_connect(run, "clicked", G_CALLBACK(start), NULL);
    pack(header, run);
    suffix = gtk_label_new("A中x   Ae\u0301x   A🙂x   A👩‍💻x");
    pack(header, suffix);
    pack(box, gtk_label_new("GTK 3"));
    for (int i = 0; i < ROWS; i++) {
        GtkWidget *line = gtk_box_new(GTK_ORIENTATION_HORIZONTAL, 4);
        gtk_widget_set_size_request(line, -1, 22);
        pack(box, line);
        labels[i] = gtk_label_new("");
        pack(line, labels[i]);
        if (use_inline) {
            GtkWidget *btn = gtk_button_new_with_label("Copy");
            g_signal_connect(btn, "clicked", G_CALLBACK(copy_link), GINT_TO_POINTER(i));
            pack(line, btn);
            if (!i)
                copy = btn;
            pack(line, gtk_label_new(" / ---------------------------------------done"));
        }
    }
    redraw(0);
    gtk_widget_show_all(window);
    g_idle_add(ready, NULL);
    gtk_main();
    gtk_widget_destroy(window);
    g_object_unref(style);
    return 0;
}
