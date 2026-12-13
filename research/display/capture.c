// Private single-output Sway test. The parent passes an already connected fd.
// Version 1 of both protocols is sufficient. Copy only the serial's green plane.
#define _GNU_SOURCE
#include <err.h>
#include <linux/input-event-codes.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <time.h>
#include <unistd.h>
#include "wlr-screencopy-unstable-v1.h"
#include "wlr-virtual-pointer-unstable-v1.h"

static struct wl_output *output;
static struct wl_shm *shm;
static struct zwlr_screencopy_manager_v1 *capture;
static struct zwlr_virtual_pointer_manager_v1 *pointers;

static void bind(void *data, struct wl_registry *registry, uint32_t name,
                 const char *interface, uint32_t version) {
#define BIND(target, type) if (!strcmp(interface, #type)) \
    target = wl_registry_bind(registry, name, &type##_interface, 1)
    BIND(output, wl_output);
    BIND(shm, wl_shm);
    BIND(capture, zwlr_screencopy_manager_v1);
    BIND(pointers, zwlr_virtual_pointer_manager_v1);
}

static struct wl_buffer *buffer;
static unsigned char *pixels;
static unsigned width, height, pitch;
static int flipped, done;

static void allocate(void *data, struct zwlr_screencopy_frame_v1 *frame,
                     unsigned format, unsigned w, unsigned h, unsigned stride) {
    if (format != WL_SHM_FORMAT_XRGB8888 && format != WL_SHM_FORMAT_ARGB8888 &&
        format != WL_SHM_FORMAT_XBGR8888 && format != WL_SHM_FORMAT_ABGR8888)
        errx(1, "unsupported pixel format %u", format);
    if (w != width || h != height || stride < width * 4)
        errx(1, "region clipped or scaled");
    pitch = stride;
    int fd = memfd_create("frame", MFD_CLOEXEC);
    if (ftruncate(fd, pitch * h)) err(1, "ftruncate");
    pixels = mmap(NULL, pitch * h, PROT_READ, MAP_SHARED, fd, 0);
    if (pixels == MAP_FAILED) err(1, "mmap");
    struct wl_shm_pool *pool = wl_shm_create_pool(shm, fd, pitch * h);
    buffer = wl_shm_pool_create_buffer(pool, 0, w, h, stride, format);
    wl_shm_pool_destroy(pool);
    close(fd);
    zwlr_screencopy_frame_v1_copy(frame, buffer);
}

static void flags(void *data, struct zwlr_screencopy_frame_v1 *f, unsigned mask) {
    flipped = mask & ZWLR_SCREENCOPY_FRAME_V1_FLAGS_Y_INVERT;
}

static void ready(void *data, struct zwlr_screencopy_frame_v1 *f,
                  unsigned hi, unsigned lo, unsigned ns) {
    printf("%llu.%09u\n", ((unsigned long long)hi << 32) + lo, ns);
    for (unsigned y = 0; y < height; ++y) {
        unsigned row = (flipped ? height - 1 - y : y) * pitch;
        for (unsigned x = 0; x < width; ++x)
            putchar_unlocked(pixels[row + x * 4 + 1]);
    }
    fflush(stdout);
    wl_buffer_destroy(buffer);
    munmap(pixels, pitch * height);
    done = 1;
}

static void failed(void *data, struct zwlr_screencopy_frame_v1 *frame) {
    errx(1, "screencopy failed");
}

static unsigned stamp(void) {
    struct timespec tv;
    clock_gettime(CLOCK_MONOTONIC, &tv);
    return tv.tv_sec * 1000 + tv.tv_nsec / 1000000;
}

int main(int argc, char **argv) {
    if (argc != 2) errx(1, "use this helper via run.py");
    struct wl_display *d = wl_display_connect_to_fd(atoi(argv[1]));
    if (!d) err(1, "connect");
    const struct wl_registry_listener registry = {.global = bind};
    const struct zwlr_screencopy_frame_v1_listener copy = {
        .buffer = allocate, .flags = flags, .ready = ready, .failed = failed
    };
    wl_registry_add_listener(wl_display_get_registry(d), &registry, NULL);
    wl_display_roundtrip(d);
    if (!output || !shm || !capture || !pointers) errx(1, "missing wlroots globals");
    struct zwlr_virtual_pointer_v1 *mouse =
        zwlr_virtual_pointer_manager_v1_create_virtual_pointer(pointers, NULL);
    wl_display_roundtrip(d);
    unsigned x, y;
    char op;
    while (scanf(" %c %u %u %u %u", &op, &x, &y, &width, &height) == 5) {
        alarm(5);
        if (op == 'c') {
            zwlr_virtual_pointer_v1_motion_absolute(mouse, stamp(), x, y, width, height);
            zwlr_virtual_pointer_v1_frame(mouse);
            wl_display_roundtrip(d);
            usleep(100000);
            for (int pressed = 1; pressed >= 0; --pressed) {
                zwlr_virtual_pointer_v1_button(mouse, stamp(), BTN_LEFT, pressed);
                zwlr_virtual_pointer_v1_frame(mouse);
            }
            wl_display_roundtrip(d);
        } else {
            done = 0;
            struct zwlr_screencopy_frame_v1 *f =
                zwlr_screencopy_manager_v1_capture_output_region(capture, 0, output, x, y, width, height);
            zwlr_screencopy_frame_v1_add_listener(f, &copy, NULL);
            while (!done)
                if (wl_display_dispatch(d) < 0) err(1, "dispatch");
            zwlr_screencopy_frame_v1_destroy(f);
        }
        alarm(0);
    }
    return 0;
}
