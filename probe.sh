#!/bin/bash
# Try each system operation of an extraction below a normal path and below the
# /.vol path of the same folder. ./7zz must be in the current folder.
# Prints ok or the error of every step and goes on after errors.
here=$(pwd)
sw_vers 2>/dev/null
uname -m
exec python3 -I - "$here/7zz" <<'PYTHON'
import ctypes, fcntl, os, shutil, stat, subprocess, sys, tempfile

SEVEN = sys.argv[1]
MAC = sys.platform == "darwin"
libc = ctypes.CDLL(None, use_errno=True)
O_EVTONLY, O_NOFOLLOW_ANY, F_GETPATH = 0x8000, 0x20000000, 50
failed = []


def check(result):
    if result == -1 or result is None:
        code = ctypes.get_errno()
        raise OSError(code, os.strerror(code))
    return result


def realpath(path):
    call = libc.realpath
    call.restype = ctypes.c_char_p
    return check(call(os.fsencode(path), None)).decode()


def getpath(path, flags=0):
    fd = os.open(path, os.O_RDONLY | os.O_NONBLOCK | flags)
    try:
        return fcntl.fcntl(fd, F_GETPATH, bytes(1024)).split(b"\0")[0].decode()
    finally:
        os.close(fd)


def rename_new(old, new):
    call = libc.renameatx_np
    call.argtypes = [ctypes.c_int, ctypes.c_char_p, ctypes.c_int, ctypes.c_char_p, ctypes.c_uint]
    check(call(-2, os.fsencode(old), -2, os.fsencode(new), 4))  # AT_FDCWD, RENAME_EXCL


def set_mark(path):
    value = b"0081;65000000;Safari;"
    call = libc.setxattr
    call.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_int]
    check(call(os.fsencode(path), b"com.apple.quarantine", value, len(value), 0, 1))


def get_mark(path):
    call = libc.getxattr
    call.restype = ctypes.c_ssize_t
    call.argtypes = [ctypes.c_char_p, ctypes.c_char_p, ctypes.c_char_p, ctypes.c_size_t, ctypes.c_uint32, ctypes.c_int]
    buffer = ctypes.create_string_buffer(4096)
    return buffer.raw[: check(call(os.fsencode(path), b"com.apple.quarantine", buffer, 4096, 0, 1))]


def opened(path, flags):
    os.close(os.open(path, os.O_RDONLY | flags))


def program(args, cwd, stdin=None, expected=0):
    done = subprocess.run(args, cwd=cwd, stdin=stdin or subprocess.DEVNULL, capture_output=True, timeout=20)
    if done.returncode != expected:
        text = (done.stderr or done.stdout).decode(errors="replace").strip()
        raise RuntimeError(f"exit {done.returncode}: {text[-300:]}")


def tree(path):
    names = []
    for folder, folders, files in os.walk(path, onerror=lambda e: (_ for _ in ()).throw(e)):
        names += [os.path.relpath(os.path.join(folder, n), path) for n in folders + files]
    return sorted(names)


def run(kind, base, top):
    def step(name, action):
        try:
            result = action()
            print(f"{kind:7} ok      {name}" + ("" if result is None else f": {result}"))
            return result
        except BaseException as error:
            failed.append((kind, name))
            print(f"{kind:7} FAILED  {name}: {type(error).__name__} {error}")

    print(f"\n== {kind}: {base}")
    step("lstat of the folder", lambda: oct(os.lstat(base).st_mode))
    step("statvfs", lambda: os.statvfs(base).f_bavail > 0)
    staging = f"{base}/.gladterm-archive-{kind}"
    contents = f"{staging}/contents"
    step("mkdir 0700 of the private folder", lambda: os.mkdir(staging, 0o700))
    step("mkdir probe", lambda: os.mkdir(f"{staging}/probe"))
    step("renameatx_np EXCL probe to contents", lambda: rename_new(f"{staging}/probe", contents))
    if not os.path.isdir(contents):
        step("mkdir contents instead", lambda: os.mkdir(contents))
    x = ["x", "-y", "-bd", "-bsp0", "-sccUTF-8", "-spd", "-snld"]
    step("7zz x a.zip in contents", lambda: program([SEVEN, *x, "--", f"{top}/a.zip"], contents))
    step("7zz x a.7z", lambda: (os.mkdir(f"{staging}/7z"), program([SEVEN, *x, "--", f"{top}/a.7z"], f"{staging}/7z"))[1])

    def seven_tar():
        os.mkdir(f"{staging}/tarred")
        with open(f"{staging}/tar", "xb") as out:
            subprocess.run([SEVEN, "x", "-so", "-bd", "--", f"{top}/a.tar.gz"], stdout=out, stderr=subprocess.DEVNULL, check=True)
        program([SEVEN, *x, "-ttar", "--", "../tar"], f"{staging}/tarred")

    step("7zz x -ttar ../tar", seven_tar)

    def system_tar():
        os.mkdir(f"{staging}/system")
        with open(f"{top}/a.tar.gz", "rb") as file:
            program(["/usr/bin/tar", "--no-same-owner", "--no-same-permissions", "-xf", "-"], f"{staging}/system", file)

    step("tar -xf - from stdin", system_tar)
    for name in ("contents", "7z", "tarred", "system"):
        step(f"walk {name}", lambda: tree(f"{staging}/{name}"))
    file, folder = f"{contents}/a/file", f"{contents}/a/b"
    step("lstat of a file", lambda: os.lstat(file).st_size)
    step("chmod of a folder", lambda: os.chmod(folder, 0o700))
    step("open O_NOFOLLOW|O_NONBLOCK", lambda: opened(file, os.O_NOFOLLOW | os.O_NONBLOCK))
    if MAC:
        step("open O_NOFOLLOW_ANY", lambda: opened(file, O_NOFOLLOW_ANY))
        step("open O_EVTONLY folder", lambda: opened(contents, O_EVTONLY))
    step("realpath of the folder itself", lambda: realpath(base))
    step("realpath of contents  <- suspect", lambda: realpath(contents))
    step("realpath of a file below", lambda: realpath(file))
    if MAC:
        step("F_GETPATH of contents (the fix)", lambda: getpath(contents, O_EVTONLY))
        step("F_GETPATH of a file (the fix)", lambda: getpath(file, O_EVTONLY))
        step("F_GETPATH through a link (the fix)", lambda: getpath(f"{contents}/a/link", O_EVTONLY))
    step("symlink", lambda: os.symlink("file", f"{contents}/a/made"))
    step("readlink", lambda: os.readlink(f"{contents}/a/made"))
    step("lstat with .. in the path", lambda: os.lstat(f"{contents}/a/b/../file").st_size)
    step("link", lambda: os.link(file, f"{contents}/a/same"))
    step("unlink", lambda: os.unlink(f"{contents}/a/same"))
    if MAC:
        step("setxattr quarantine on a file", lambda: set_mark(file))
        step("setxattr quarantine on a folder", lambda: set_mark(folder))
        step("getxattr quarantine", lambda: get_mark(file))

        def locked():
            os.chmod(file, 0o444)
            try:
                set_mark(file)
            finally:
                os.chmod(file, 0o644)

        step("setxattr on a file with 0444 (may fail)", locked)

        def writable():
            os.chmod(file, 0o444)
            os.chmod(file, 0o644)
            set_mark(file)
            os.chmod(file, 0o444)
            return oct(stat.S_IMODE(os.lstat(file).st_mode))

        step("chmod, setxattr, chmod back", writable)
    step("publish a file by renameatx_np", lambda: rename_new(file, f"{base}/file {kind}"))
    step("refuse a taken name (EEXIST expected)", lambda: taken(f"{contents}/a/b/nested", f"{base}/file {kind}"))
    step("publish the folder by renameatx_np", lambda: rename_new(contents, f"{base}/out {kind}"))
    step("list the result", lambda: sorted(os.listdir(f"{base}/out {kind}")))
    step("remove the private folder", lambda: shutil.rmtree(staging))


def taken(old, new):
    try:
        rename_new(old, new)
    except FileExistsError:
        return "EEXIST"
    raise RuntimeError("it replaced the file")


top = os.path.realpath(tempfile.mkdtemp(prefix="gladterm-probe-"))
os.makedirs(f"{top}/a/b")
for name, text in (("file", "1"), ("b/nested", "2")):
    with open(f"{top}/a/{name}", "w") as file:
        file.write(text)
os.symlink("file", f"{top}/a/link")
for name in ("a.zip", "a.7z"):
    try:
        program([SEVEN, "a", "-bd", "-snl", "--", name, "a"], top)
    except BaseException as error:
        print("setup", name, error)
try:
    program(["tar", "-czf", "a.tar.gz", "a"], top)
except BaseException as error:
    print("setup tar", error)
os.mkdir(f"{top}/in")
info = os.lstat(f"{top}/in")
run("normal", f"{top}/in", top)
if MAC:
    vol = f"/.vol/{info.st_dev}/{info.st_ino}"
    for path in ("/.vol", f"/.vol/{info.st_dev}", vol):
        try:
            print("lstat", path, oct(os.lstat(path).st_mode))
        except OSError as error:
            print("lstat", path, error)
    run("vol", vol, top)
print("\nFailed:", failed or "nothing")
PYTHON
