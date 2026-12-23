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
    Flatpak,
    Snap,
    Nix,
    MacApp,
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
        } else if let Some(install) = Self::copied(dir) {
            install
        } else if dir.ends_with("native-ui/target/release")
            // An extracted archive has the same folders without the sources.
            && dir.ancestors().nth(2).is_some_and(|ui| exists(&ui.join("Cargo.toml")))
        {
            Self::Source
        } else {
            Self::Other
        }
    }

    /// scripts/run-copy.sh gives each build a folder in one of these.
    fn copied(dir: &Path) -> Option<Self> {
        const COPIES: [(&str, Install); 3] = [
            ("gladterm/appimage", Install::AppImage),
            ("gladterm/snap", Install::Snap),
            ("com.gladterm.GladTerm/data/programs", Install::Flatpak),
        ];
        let folder = dir.parent()?;
        COPIES
            .into_iter()
            .find(|(path, _)| folder.ends_with(path))
            .map(|(_, install)| install)
    }
}

#[cfg(test)]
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
            ("/home/me/.cache/gladterm/snap/1f2e", "", Install::Snap),
            (
                "/home/me/.var/app/com.gladterm.GladTerm/data/programs/1f2e",
                "",
                Install::Flatpak,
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
            (checkout, "", Install::Other),
            ("/opt/gladterm", "", Install::Other),
        ] {
            assert_eq!(kind(dir, present), install, "{dir} {present}");
        }
    }
}
