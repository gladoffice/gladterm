#[cfg(feature = "ghostty")]
use std::path::PathBuf;
use std::{env, path::Path, process::Command};

#[path = "packaging/windows/resources.rs"]
mod resources;

/// Ask Git about this checkout, not about an enclosing repository.
fn git(args: &[&str]) -> Option<String> {
    if !Path::new(".git").exists() {
        return None;
    }
    let output = Command::new("git").args(args).output().ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| text.trim().to_owned())
}

/// Add the commit to the package version. A dirty marker would need a rebuild on
/// every edit, so scripts/package-linux.sh checks for a clean tree instead.
fn version() {
    println!("cargo:rerun-if-env-changed=GLADTERM_BUILD_COMMIT");
    let commit = env::var("GLADTERM_BUILD_COMMIT").ok().or_else(|| {
        // The reflog also records commits while the branch ref is packed.
        let branch = git(&["rev-parse", "--symbolic-full-name", "HEAD"])?;
        for name in ["HEAD", "logs/HEAD", &branch] {
            let path = git(&["rev-parse", "--git-path", name])?;
            if Path::new(&path).exists() {
                println!("cargo:rerun-if-changed={path}");
            }
        }
        git(&["rev-parse", "--short=12", "HEAD"])
    });
    let mut version = env::var("CARGO_PKG_VERSION").unwrap();
    if let Some(commit) = commit.filter(|commit| !commit.is_empty()) {
        version += &format!(" ({commit})");
    }
    println!("cargo:rustc-env=GLADTERM_VERSION={version}");
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    version();
    resources::embed(
        "packaging/windows".as_ref(),
        &[
            ("gladterm", "GladTerm command line"),
            ("gladtermd", "GladTerm session service"),
            ("gladterm-adapter", "GladTerm Chat adapter"),
            ("gladterm-acp", "GladTerm ACP adapter"),
            ("gladterm-codex", "GladTerm Codex adapter"),
            ("gladterm-claude", "GladTerm Claude Code adapter"),
        ],
        true,
    );
    // The first thread gets one megabyte on Windows and eight on Linux.
    if env::var("CARGO_CFG_TARGET_ENV").is_ok_and(|env| env == "msvc") {
        println!("cargo:rustc-link-arg-bins=/STACK:8388608");
    }
    #[cfg(feature = "ghostty")]
    ghostty();
}

/// Link the library that scripts/build_ghostty.py makes for this target.
#[cfg(feature = "ghostty")]
fn ghostty() {
    println!("cargo:rerun-if-env-changed=GHOSTTY_VT_DIR");
    let target = env::var("TARGET").unwrap();
    let prefix = env::var_os("GHOSTTY_VT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new("target/vt").join(&target));
    let include = prefix.join("include");
    let lib = prefix.join("lib");
    let windows = env::var("CARGO_CFG_WINDOWS").is_ok();
    let (name, archive) = if windows {
        ("ghostty-vt-static", lib.join("ghostty-vt-static.lib"))
    } else {
        ("ghostty-vt", lib.join("libghostty-vt.a"))
    };
    let shared = lib.join("libghostty-vt.so");
    assert!(
        archive.is_file() || shared.is_file(),
        "run python3 scripts/build_ghostty.py {target} before enabling the ghostty feature"
    );
    println!("cargo:rerun-if-changed=native/ghostty.c");
    println!("cargo:rerun-if-changed={}", include.display());
    println!("cargo:rerun-if-changed={}", lib.display());
    cc::Build::new()
        .file("native/ghostty.c")
        .include(include)
        // Without this, Windows expects a DLL.
        .define("GHOSTTY_STATIC", None)
        .std("c11")
        .opt_level(2)
        .extra_warnings(true)
        .compile("gladtermvt");
    println!("cargo:rustc-link-search=native={}", lib.display());
    if archive.is_file() {
        if windows {
            // Before the engine, whose copies of memcpy, strlen and others
            // would replace the faster ones of Windows in the whole program.
            let features = env::var("CARGO_CFG_TARGET_FEATURE").unwrap_or_default();
            let fixed = features.split(',').any(|name| name == "crt-static");
            for name in ["vcruntime", "ucrt"] {
                println!(
                    "cargo:rustc-link-lib={}{name}",
                    if fixed { "lib" } else { "" }
                );
            }
        }
        println!("cargo:rustc-link-lib=static={name}");
        if windows {
            println!("cargo:rustc-link-lib=ntdll");
        }
    } else {
        // Local Arch binaries share libhwy and libsimdutf from this same
        // directory. DT_RPATH, unlike DT_RUNPATH, includes indirect deps.
        let lib = lib.canonicalize().unwrap();
        println!(
            "cargo:rustc-link-arg=-Wl,--disable-new-dtags,-rpath,{}",
            lib.display()
        );
        println!("cargo:rustc-link-lib=dylib=ghostty-vt");
    }
}
