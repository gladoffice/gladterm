use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    if env::var_os("CARGO_FEATURE_GHOSTTY").is_none() {
        return;
    }
    println!("cargo:rerun-if-env-changed=GHOSTTY_VT_DIR");
    let prefix = env::var_os("GHOSTTY_VT_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("target/vt/out"));
    let include = prefix.join("include");
    let lib = prefix.join("lib");
    let archive = lib.join("libghostty-vt.a");
    let shared = lib.join("libghostty-vt.so");
    assert!(
        archive.is_file() || shared.is_file(),
        "run scripts/build-ghostty.sh before enabling the ghostty feature"
    );
    println!("cargo:rerun-if-changed=native/ghostty.c");
    println!("cargo:rerun-if-changed={}", include.display());
    println!("cargo:rerun-if-changed={}", lib.display());
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let obj = out.join("ghostty.o");
    let mut cc = Command::new("cc");
    cc.args(["-std=c11", "-Wall", "-Wextra", "-O2", "-fPIC", "-I"])
        .arg(include)
        .args(["-c", "native/ghostty.c", "-o"])
        .arg(&obj);
    assert!(cc.status().expect("cc").success());
    let mut ar = Command::new("ar");
    ar.arg("crs").arg(out.join("libgladtermvt.a")).arg(obj);
    assert!(ar.status().expect("ar").success());
    println!("cargo:rustc-link-search=native={}", out.display());
    println!("cargo:rustc-link-search=native={}", lib.display());
    println!("cargo:rustc-link-lib=static=gladtermvt");
    if archive.is_file() {
        println!("cargo:rustc-link-lib=static=ghostty-vt");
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
