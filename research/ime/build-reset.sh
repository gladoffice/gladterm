#!/bin/bash
# Linux Xvfb experiment only. Never change the installed package or gladterm-ui.
set -eu
cd "$(dirname "$0")/../.."
export RUSTUP_HOME="${RUSTUP_HOME:-$PWD/target/toolchain}"
export LIBRARY_PATH="$PWD/native-ui/target/lib${LIBRARY_PATH:+:$LIBRARY_PATH}"
work=$PWD/native-ui/target/xim-reset
mkdir -p "$work/probe"
source_dir=("${CARGO_HOME:-$HOME/.cargo}"/registry/src/*/gpui_platform_linux-0.3.0)
test -d "${source_dir[0]}" || { echo "Build native-ui first." >&2; exit 1; }
cp -rT "${source_dir[0]}" "$work/linux"
ln -sfn "$PWD/native-ui/src" "$work/probe/src"
ln -sfn "$PWD/ui" "$work/ui"
cp native-ui/Cargo.lock "$work/probe"
sed 's/^name = "gladterm-ui"/name = "gladterm-xim-probe"/' native-ui/Cargo.toml > "$work/probe/Cargo.toml"
cat >> "$work/probe/Cargo.toml" <<'CARGO'

[patch.crates-io]
gpui_platform_linux = { path = "../linux" }
CARGO
python3 - "$work/linux/src/linux/x11" <<'PY'
from pathlib import Path
import sys
base = Path(sys.argv[1])
def insert(file, before, code):
    path = base / file
    text = path.read_text()
    assert text.count(before) == 1
    path.write_text(text.replace(before, code + before))
# Only keycode 72 in the private Xvfb's US layout. A product needs a
# semantic focus transition and a policy for discarded IME content.
path = base / 'client.rs'
marker = "    fn xim_handle_event(&self, event: Event) -> Option<()> {"
assert path.read_text().count(marker) == 1
path.write_text(path.read_text().replace(marker,marker+"""
        if let Event::KeyPress(key) = &event
            && key.detail == 72 && !self.0.borrow().composing
        {
            eprintln!("XIM reset before F6");
            self.reset_ime();
        }
"""))
insert("xim_handler.rs", "    fn handle_commit(", """
    fn handle_reset_ic(&mut self, _: &mut C, _: u16, _: u16, text: &str) -> Result<(), ClientError> {
        eprintln!("XIM reset reply, preedit bytes {}", text.len());
        Ok(())
    }
""")
PY
rustup run 1.100.1 cargo build --manifest-path "$work/probe/Cargo.toml" --target-dir "$PWD/native-ui/target" --release --offline -j2
