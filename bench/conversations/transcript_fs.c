// Show thousands of large transcripts that share a small pool of blocks.
// A read-only FUSE file system without libfuse. See ../conversations.md.
//
//   transcript_fs FOLDER POOL PLAN COUNTER
//
// Each line of PLAN is "NAME BLOCKS MTIME OVERSIZED". A file is a row of
// blocks of the pool, picked by its number and theirs. Every block starts with
// a record that holds the text "needle-00000000-00000000". It gets the number
// of the file and of the block, so each block can be found on its own. The
// first block of the pool is the first one of every file, and its first
// "00000000-0000-0000-0000-000000000000" becomes the end of the file's name.
// Blocks 1 to OVERSIZED of a file are one record. COUNTER receives the number
// of bytes that the kernel asked for, with its readahead and without what it
// still had in memory.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <linux/fuse.h>
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/socket.h>
#include <sys/stat.h>
#include <sys/uio.h>
#include <sys/wait.h>
#include <unistd.h>

#define BLOCK (256 * 1024)
#define MAX_READ (1024 * 1024)
#define UUID "00000000-0000-0000-0000-000000000000"

struct file {
    char name[128];
    uint64_t blocks, mtime, oversized;
};

static struct file *files;
static size_t count;
static const char *pool;
static uint64_t pool_blocks;
static size_t needle, uuid;
static volatile uint64_t *served;
static int device;

static void check(int ok, const char *what) {
    if (!ok) {
        perror(what);
        exit(1);
    }
}

static int by_name(const void *a, const void *b) {
    return strcmp(((const struct file *)a)->name, ((const struct file *)b)->name);
}

static uint64_t mix(uint64_t x) {
    x = (x ^ (x >> 30)) * 0xbf58476d1ce4e5b9u;
    x = (x ^ (x >> 27)) * 0x94d049bb133111ebu;
    return x ^ (x >> 31);
}

static void block(size_t number, uint64_t at, char *out) {
    const struct file *file = &files[number];
    if (at > 0 && at <= file->oversized) {
        memset(out, 'x', BLOCK);
        if (at == file->oversized)
            out[BLOCK - 1] = '\n';
        return;
    }
    uint64_t from = at ? 1 + mix(((uint64_t)number << 32) + at) % (pool_blocks - 1) : 0;
    memcpy(out, pool + from * BLOCK, BLOCK);
    char text[32];
    snprintf(text, sizeof text, "%08zu-%08llu", number, (unsigned long long)at);
    // The same place in every block but the first one.
    char *place = at ? out + needle : memmem(out, BLOCK, "needle-", 7);
    memcpy(place + 7, text, 17);
    if (!at && uuid) {
        size_t length = strlen(file->name) - strlen(".jsonl");
        memcpy(out + uuid, file->name + length - 36, 36);
    }
}

static void reply(uint64_t unique, int error, const void *data, size_t length) {
    struct fuse_out_header head = {sizeof head + (error ? 0 : length), -error, unique};
    struct iovec parts[2] = {{&head, sizeof head}, {(void *)data, error ? 0 : length}};
    // The caller can be gone by now.
    if (writev(device, parts, 2) < 0 && errno != ENOENT && errno != EINVAL)
        check(0, "reply");
}

static struct fuse_attr attributes(uint64_t node) {
    struct fuse_attr a = {.ino = node, .uid = getuid(), .gid = getgid(), .blksize = 4096};
    if (node == FUSE_ROOT_ID) {
        a.mode = S_IFDIR | 0500;
        a.nlink = 2;
    } else {
        const struct file *file = &files[node - 2];
        a.mode = S_IFREG | 0400;
        a.nlink = 1;
        a.size = file->blocks * BLOCK;
        a.blocks = a.size / 512;
        a.atime = a.mtime = a.ctime = file->mtime;
    }
    return a;
}

static void read_file(uint64_t unique, size_t number, uint64_t offset, size_t size) {
    static char *out, *one;
    if (!out) {
        out = malloc(MAX_READ);
        one = malloc(BLOCK);
    }
    uint64_t end = files[number].blocks * BLOCK;
    size_t done = 0;
    if (size > MAX_READ)
        size = MAX_READ;
    if (offset >= end)
        size = 0;
    else if (size > end - offset)
        size = end - offset;
    while (done < size) {
        uint64_t at = offset + done;
        size_t skip = at % BLOCK, part = BLOCK - skip;
        if (part > size - done)
            part = size - done;
        block(number, at / BLOCK, one);
        memcpy(out + done, one + skip, part);
        done += part;
    }
    *served += size;
    reply(unique, 0, out, size);
}

static void list(uint64_t unique, uint64_t offset, size_t size) {
    static char out[MAX_READ];
    size_t used = 0;
    if (size > sizeof out)
        size = sizeof out;
    for (; offset < count; offset++) {
        size_t length = strlen(files[offset].name);
        size_t need = FUSE_DIRENT_ALIGN(FUSE_NAME_OFFSET + length);
        if (used + need > size)
            break;
        struct fuse_dirent *entry = (struct fuse_dirent *)(out + used);
        memset(entry, 0, need);
        entry->ino = offset + 2;
        entry->off = offset + 1;
        entry->namelen = length;
        entry->type = S_IFREG >> 12;
        memcpy(entry->name, files[offset].name, length);
        used += need;
    }
    reply(unique, 0, out, used);
}

static void serve(void) {
    static char buffer[MAX_READ + 4096];
    for (;;) {
        ssize_t got = read(device, buffer, sizeof buffer);
        if (got < 0 && errno == ENODEV)
            return; // Unmounted.
        if (got < 0 && (errno == EINTR || errno == ENOENT || errno == EAGAIN))
            continue;
        check(got >= (ssize_t)sizeof(struct fuse_in_header), "request");
        struct fuse_in_header *in = (void *)buffer;
        void *body = in + 1;
        switch (in->opcode) {
        case FUSE_INIT: {
            struct fuse_init_in *ask = body;
            struct fuse_init_out out = {
                .major = FUSE_KERNEL_VERSION,
                .minor = 31,
                .max_readahead = ask->max_readahead,
                .flags = FUSE_ASYNC_READ | FUSE_MAX_PAGES,
                .max_background = 16,
                .congestion_threshold = 12,
                .max_write = MAX_READ,
                .time_gran = 1,
                .max_pages = MAX_READ / 4096,
            };
            reply(in->unique, 0, &out, sizeof out);
            break;
        }
        case FUSE_LOOKUP: {
            struct file key;
            snprintf(key.name, sizeof key.name, "%.127s", (char *)body);
            struct file *found = bsearch(&key, files, count, sizeof key, by_name);
            if (!found || in->nodeid != FUSE_ROOT_ID) {
                reply(in->unique, ENOENT, NULL, 0);
                break;
            }
            uint64_t node = found - files + 2;
            struct fuse_entry_out out = {.nodeid = node, .entry_valid = 3600, .attr_valid = 3600};
            out.attr = attributes(node);
            reply(in->unique, 0, &out, sizeof out);
            break;
        }
        case FUSE_GETATTR: {
            struct fuse_attr_out out = {.attr_valid = 3600, .attr = attributes(in->nodeid)};
            reply(in->unique, 0, &out, sizeof out);
            break;
        }
        case FUSE_OPEN:
        case FUSE_OPENDIR: {
            // Files on a disk stay in memory after they are closed, too.
            struct fuse_open_out out = {.open_flags = FOPEN_KEEP_CACHE};
            reply(in->unique, 0, &out, sizeof out);
            break;
        }
        case FUSE_READ: {
            struct fuse_read_in *ask = body;
            read_file(in->unique, in->nodeid - 2, ask->offset, ask->size);
            break;
        }
        case FUSE_READDIR: {
            struct fuse_read_in *ask = body;
            list(in->unique, ask->offset, ask->size);
            break;
        }
        case FUSE_STATFS: {
            struct fuse_statfs_out out = {.st = {.bsize = 4096, .namelen = 127}};
            reply(in->unique, 0, &out, sizeof out);
            break;
        }
        case FUSE_FORGET:
        case FUSE_BATCH_FORGET:
        case FUSE_INTERRUPT:
            break; // These have no reply.
        case FUSE_FLUSH:
        case FUSE_RELEASE:
        case FUSE_RELEASEDIR:
        case FUSE_DESTROY:
            reply(in->unique, 0, NULL, 0);
            break;
        default:
            reply(in->unique, ENOSYS, NULL, 0);
        }
    }
}

// fusermount3 opens the device and passes it on.
static int mount_at(const char *folder) {
    int ends[2];
    check(!socketpair(AF_UNIX, SOCK_STREAM, 0, ends), "socketpair");
    pid_t child = fork();
    check(child >= 0, "fork");
    if (!child) {
        char number[16];
        snprintf(number, sizeof number, "%d", ends[0]);
        close(ends[1]);
        setenv("_FUSE_COMMFD", number, 1);
        execlp("fusermount3", "fusermount3", "-o",
               "ro,nosuid,nodev,fsname=transcripts,subtype=transcripts", "--", folder, NULL);
        check(0, "fusermount3");
    }
    close(ends[0]);
    char byte, control[CMSG_SPACE(sizeof(int))];
    struct iovec part = {&byte, 1};
    struct msghdr message = {.msg_iov = &part, .msg_iovlen = 1,
                             .msg_control = control, .msg_controllen = sizeof control};
    ssize_t got = recvmsg(ends[1], &message, MSG_CMSG_CLOEXEC);
    int status;
    waitpid(child, &status, 0);
    struct cmsghdr *passed = got > 0 ? CMSG_FIRSTHDR(&message) : NULL;
    if (!passed || status) {
        fprintf(stderr, "Cannot mount %s\n", folder);
        exit(1);
    }
    int fd;
    memcpy(&fd, CMSG_DATA(passed), sizeof fd);
    return fd;
}

int main(int argc, char **argv) {
    if (argc != 5) {
        fprintf(stderr, "Usage: transcript_fs FOLDER POOL PLAN COUNTER\n");
        return 2;
    }
    int fd = open(argv[2], O_RDONLY | O_CLOEXEC);
    struct stat info;
    check(fd >= 0 && !fstat(fd, &info), argv[2]);
    pool_blocks = info.st_size / BLOCK;
    pool = mmap(NULL, info.st_size, PROT_READ, MAP_SHARED, fd, 0);
    check(pool != MAP_FAILED && pool_blocks > 1, argv[2]);
    const char *place = memmem(pool + BLOCK, BLOCK, "needle-", 7);
    check(place != NULL, "needle");
    needle = place - pool - BLOCK;
    place = memmem(pool, BLOCK, UUID, 36);
    uuid = place ? place - pool : 0;

    FILE *plan = fopen(argv[3], "r");
    check(plan != NULL, argv[3]);
    struct file next;
    unsigned long long blocks, mtime, oversized;
    while (fscanf(plan, "%127s %llu %llu %llu", next.name, &blocks, &mtime, &oversized) == 4) {
        next.blocks = blocks;
        next.mtime = mtime;
        next.oversized = oversized;
        if (count % 4096 == 0)
            check((files = realloc(files, (count + 4096) * sizeof next)) != NULL, "memory");
        files[count++] = next;
    }
    fclose(plan);
    qsort(files, count, sizeof next, by_name);

    fd = open(argv[4], O_RDWR | O_CREAT | O_CLOEXEC, 0600);
    check(fd >= 0 && !ftruncate(fd, sizeof *served), argv[4]);
    served = mmap(NULL, sizeof *served, PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
    check(served != MAP_FAILED, argv[4]);
    device = mount_at(argv[1]);
    serve();
    return 0;
}
