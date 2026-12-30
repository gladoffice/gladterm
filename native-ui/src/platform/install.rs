//! How this copy of GladTerm was installed, judged by where it runs.
use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Install {
    /// The website command and scripts/install.sh from the tar.gz archive.
    Script,
    Deb,
    Rpm,
    /// An RPM on openSUSE, which has no dnf.
    Zypper,
    Arch,
    AppImage,
    Nix,
    MacApp,
    WindowsSetup,
    WindowsZip,
    /// The macOS application or the AppImage installed with a Homebrew Cask.
    Homebrew,
    Snap,
    Scoop,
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
        // Fedora also offers zypper, so a file of SUSE itself has to decide.
        const DATABASES: [(&str, Install); 6] = [
            ("/var/lib/dpkg/info/gladterm.list", Install::Deb),
            // The AUR package. Every helper has its own command.
            ("/usr/share/licenses/gladterm-bin", Install::Other),
            ("/var/lib/pacman/local", Install::Arch),
            ("/etc/products.d/baseproduct", Install::Zypper),
            ("/usr/lib/sysimage/rpm", Install::Rpm),
            ("/var/lib/rpm", Install::Rpm),
        ];
        // Homebrew keeps a folder for each cask that it installed.
        const CASKS: [&str; 3] = [
            "/opt/homebrew/Caskroom/gladterm",
            "/usr/local/Caskroom/gladterm",
            "/home/linuxbrew/.linuxbrew/Caskroom/gladterm",
        ];
        let or_homebrew = |install| {
            if CASKS.iter().any(|cask| exists(Path::new(cask))) {
                Self::Homebrew
            } else {
                install
            }
        };
        if dir == Path::new("/usr/libexec/gladterm") {
            DATABASES
                .into_iter()
                .find(|(path, _)| exists(Path::new(path)))
                .map_or(Self::Other, |(_, install)| install)
        } else if dir.starts_with("/nix/store") {
            Self::Nix
        } else if dir.starts_with("/snap/gladterm")
            || dir.starts_with("/var/lib/snapd/snap/gladterm")
        {
            Self::Snap
        } else if dir.ends_with("Contents/MacOS") {
            or_homebrew(Self::MacApp)
        } else if dir.ends_with(".local/lib/gladterm") {
            Self::Script
        } else if gladterm_control::in_appimage_cache(dir) {
            or_homebrew(Self::AppImage)
        } else if exists(&dir.join("unins000.exe")) {
            // Inno Setup puts its uninstaller beside the programs.
            Self::WindowsSetup
        } else if exists(&dir.join("scoop-install.json")) {
            // Scoop describes there what it installed.
            Self::Scoop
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
            (package, "/usr/share/licenses/gladterm-bin", Install::Other),
            (package, "/usr/lib/sysimage/rpm", Install::Rpm),
            (package, "/var/lib/rpm", Install::Rpm),
            (package, "/etc/products.d/baseproduct", Install::Zypper),
            (package, "", Install::Other),
            (
                "/home/me/.cache/gladterm/appimage/1f2e",
                "",
                Install::AppImage,
            ),
            (
                "/home/me/.cache/gladterm/appimage/1f2e",
                "/home/linuxbrew/.linuxbrew/Caskroom/gladterm",
                Install::Homebrew,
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
                "/Applications/GladTerm.app/Contents/MacOS",
                "/opt/homebrew/Caskroom/gladterm",
                Install::Homebrew,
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
            (
                "/apps/gladterm/current",
                "/apps/gladterm/current/scoop-install.json",
                Install::Scoop,
            ),
            ("/snap/gladterm/12/usr/libexec/gladterm", "", Install::Snap),
            (
                "/var/lib/snapd/snap/gladterm/12/usr/libexec/gladterm",
                "",
                Install::Snap,
            ),
            (checkout, "", Install::Other),
            ("/opt/gladterm", "", Install::Other),
        ] {
            assert_eq!(kind(dir, present), install, "{dir} {present}");
        }
    }
}
