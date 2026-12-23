//! How this copy of GladTerm was installed, judged by where it runs.
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    /// The website command and scripts/install.sh from the tar.gz archive.
    Script,
    Deb,
    Rpm,
    Arch,
    AppImage,
    Nix,
    MacApp,
    WindowsSetup,
    WindowsZip,
    Source,
    Other,
}

impl Install {
    pub fn detect() -> Self {
        std::env::current_exe()
            .ok()
            .and_then(|exe| Some(Self::in_folder(exe.parent()?, Path::exists)))
            .unwrap_or(Self::Other)
    }

    fn in_folder(dir: &Path, exists: impl Fn(&Path) -> bool) -> Self {
        // The deb, rpm and Arch packages share one layout. Ask which package
        // database this system has.
        const DATABASES: [(&str, Install); 4] = [
            ("/var/lib/dpkg/info/gladterm.list", Install::Deb),
            ("/var/lib/pacman/local", Install::Arch),
            ("/usr/lib/sysimage/rpm", Install::Rpm),
            ("/var/lib/rpm", Install::Rpm),
        ];
        if dir == Path::new("/usr/libexec/gladterm") {
            DATABASES
                .into_iter()
                .find(|(path, _)| exists(Path::new(path)))
                .map_or(Self::Other, |(_, install)| install)
        } else if dir.starts_with("/nix/store") {
            Self::Nix
        } else if dir.ends_with("Contents/MacOS") {
            Self::MacApp
        } else if dir.ends_with(".local/lib/gladterm") {
            Self::Script
        } else if dir
            .parent()
            .is_some_and(|p| p.ends_with("gladterm/appimage"))
        {
            Self::AppImage
        } else if exists(&dir.join("unins000.exe")) {
            // Inno Setup puts its uninstaller beside the programs.
            Self::WindowsSetup
        } else if exists(&dir.join("gladterm-start.exe")) {
            Self::WindowsZip
        } else if dir.ends_with("native-ui/target/release")
            // An extracted archive has the same folders without the sources.
            && dir.ancestors().nth(2).is_some_and(|ui| exists(&ui.join("Cargo.toml")))
        {
            Self::Source
        } else {
            Self::Other
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn folders_and_package_databases_tell_the_kind() {
        let kind = |dir: &str, present: &str| {
            Install::in_folder(Path::new(dir), |path| path == Path::new(present))
        };
        let package = "/usr/libexec/gladterm";
        let checkout = "/src/gladterm/native-ui/target/release";
        for (dir, present, install) in [
            ("/home/me/.local/lib/gladterm", "", Install::Script),
            ("/home/me/.local/lib/gladterm-daily", "", Install::Other),
            (package, "/var/lib/dpkg/info/gladterm.list", Install::Deb),
            (package, "/var/lib/pacman/local", Install::Arch),
            (package, "/usr/lib/sysimage/rpm", Install::Rpm),
            (package, "/var/lib/rpm", Install::Rpm),
            (package, "", Install::Other),
            (
                "/home/me/.cache/gladterm/appimage/1f2e",
                "",
                Install::AppImage,
            ),
            (
                "/nix/store/abc-gladterm-1.0.0/libexec/gladterm",
                "",
                Install::Nix,
            ),
            (
                "/Applications/GladTerm.app/Contents/MacOS",
                "",
                Install::MacApp,
            ),
            (
                checkout,
                "/src/gladterm/native-ui/Cargo.toml",
                Install::Source,
            ),
            (
                "/Programs/GladTerm",
                "/Programs/GladTerm/unins000.exe",
                Install::WindowsSetup,
            ),
            (
                "/tools/gladterm",
                "/tools/gladterm/gladterm-start.exe",
                Install::WindowsZip,
            ),
            (checkout, "", Install::Other),
            ("/opt/gladterm", "", Install::Other),
        ] {
            assert_eq!(kind(dir, present), install, "{dir} {present}");
        }
    }
}
