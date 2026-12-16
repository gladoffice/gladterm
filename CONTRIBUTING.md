# Contributing to GladTerm

We welcome bug reports, feature requests, documentation fixes and code. Start with the task you want to complete and where you get stuck.

Use sample data in reports, screenshots and tests. Remove private paths, hostnames, tokens, pairing codes and conversation history. Follow the [security policy](SECURITY.md) to report a possible vulnerability privately.

## Run a local build

Install the [Linux prerequisites](docs/guide/README.md#build-and-install), including Rust 1.100.1 for GPUI. Build the daemon and desktop separately from the repository root.

```bash
cargo build --release --locked
./native-ui/build.sh
```

Run `./gladterm open` for a first launch. If you already use GladTerm, [try the build on a private socket](docs/guide/README.md#isolate-a-development-build) to keep your daily sessions running on their current service.

For Android and iOS, see the [mobile build and test guide](mobile/README.md#build).

## Make a focused change

- Solve one user problem. Keep the terminal usable with enhancements disabled. Prefer an existing [extension interface](docs/extensions/README.md) for program-specific behavior.
- Keep desktop OS integration in `native-ui/src/platform/`. Try interface changes in a compact window with the keyboard and mouse. For input changes, check focus, Chinese composition and wide characters.
- Test a user action and its visible result. For example, set a shell variable, detach, reattach and print its value. Use temporary home directories, private sockets and test programs.
- Update the relevant guide in American English. Keep [README.zh.md](README.zh.md) in sync with [README.md](README.md). After editing source translations, run `python3 scripts/localize.py` with upstream OpenCC to generate Traditional Chinese from Simplified Chinese.

## Check and submit

Keep checks focused while developing. Before committing code, run the affected package’s tests and lint, then the relevant interaction tests.

For the daemon and CLI, run these checks from the root. The session tests use the release build, Xvfb and xauth.

```bash
cargo test --release --locked
cargo clippy --release --locked --all-targets -- -D warnings
tests/run.sh tests.test_daemon
```

For the desktop, follow the [GPUI test and Clippy instructions](native-ui/README.md#checks). For example, `native-ui/tests/run.sh native-ui/tests/grid.py` checks keyboard, mouse and clipboard behavior on a private display.

The [Linux workflow](.github/workflows/ci.yml) runs rustfmt, Clippy, Ruff, ShellCheck, translation and dependency checks, unit tests and isolated desktop tests. Run `ruff check .` for Python changes. For Rust dependencies, `cargo machete` can flag unused entries for review. Check feature-specific and build-script use before removing a dependency. Update the [inventory](NOTICE.md#updating-notices) after changing a lockfile. New assets need an origin, rights holder, applicable terms and redistribution review.

Write commits in English. Use three to six lines in the body to explain the change, checks and numerical results. In the pull request, tell reviewers how to try the change and mention any checks you could not run.

Contributions to GladTerm are licensed under the [Apache License 2.0](LICENSE).
