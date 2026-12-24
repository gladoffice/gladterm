//! The icon, version and manifest of the Windows programs. Build scripts
//! include this file, so a plain `cargo build` has them too.
use std::{env, fs, path::Path, path::PathBuf, process::Command};

/// Link the resources into each program. `folder` is packaging/windows and the
/// second name of a program is what Task Manager shows. A program can have only
/// one manifest.
pub fn embed(folder: &Path, programs: &[(&str, &str)], manifest: bool) {
    let cargo = |name: &str| env::var(name).unwrap_or_default();
    if cargo("CARGO_CFG_TARGET_OS") != "windows" || cargo("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    let folder = env::current_dir().unwrap().join(folder);
    let file = |name: &str| {
        let path = folder.join(name).to_str().unwrap().to_owned();
        println!("cargo:rerun-if-changed={path}");
        path
    };
    println!("cargo:rerun-if-env-changed=RC");
    file("resources.rs");
    let package = fs::read_to_string(file("../../Cargo.toml")).unwrap();
    let field = |name: &str| {
        let value = package.lines().find_map(|line| line.strip_prefix(name));
        value.unwrap().trim_matches([' ', '=', '"'])
    };
    let version = field("version");
    let numbers = version.split('-').next().unwrap().replace('.', ",");
    let numbers = format!("{numbers},{}", field("build-number"));
    let icon = file("gladterm.ico").replace('\\', r"\\");
    let rules = file("gladterm.manifest").replace('\\', r"\\");
    // Type 24 is a manifest and name 1 its use for a program.
    let rules = if manifest {
        format!("1 24 \"{rules}\"")
    } else {
        String::new()
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let compiler = compiler();
    for (program, title) in programs {
        let source = out.join(format!("{program}.rc"));
        let resource = source.with_extension("res");
        // 040904B0 is American English in Unicode.
        let text = format!(
            r#"#pragma code_page(65001)
1 ICON "{icon}"
{rules}
1 VERSIONINFO
FILEVERSION {numbers}
PRODUCTVERSION {numbers}
FILEOS 0x40004
FILETYPE 1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "Tom Chen & GladTerm contributors"
      VALUE "FileDescription", "{title}"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "{program}"
      VALUE "LegalCopyright", "Copyright 2026 Tom Chen & GladTerm contributors. Apache License 2.0."
      VALUE "OriginalFilename", "{program}.exe"
      VALUE "ProductName", "GladTerm"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#
        );
        fs::write(&source, text).unwrap();
        let result = Command::new(&compiler)
            .args(["/nologo", "/fo"])
            .args([&resource, &source])
            .output()
            .unwrap_or_else(|e| panic!("Cannot run {}: {e}", compiler.display()));
        assert!(
            result.status.success(),
            "{}",
            String::from_utf8_lossy(&result.stdout)
        );
        println!("cargo:rustc-link-arg-bin={program}={}", resource.display());
    }
}

/// `rc.exe` of the newest Windows SDK. The linker needs that SDK anyway.
fn compiler() -> PathBuf {
    if let Some(path) = env::var_os("RC") {
        return path.into();
    }
    let programs = env::var_os("ProgramFiles(x86)").unwrap_or_default();
    let kits = Path::new(&programs).join(r"Windows Kits\10\bin");
    // Windows on ARM runs the x64 program too.
    fs::read_dir(&kits)
        .into_iter()
        .flatten()
        .filter_map(|kit| Some(kit.ok()?.path().join(r"x64\rc.exe")))
        .filter(|path| path.is_file())
        .max()
        .unwrap_or_else(|| {
            panic!(
                "Install the Windows SDK or set RC to rc.exe. Nothing in {}.",
                kits.display()
            )
        })
}
