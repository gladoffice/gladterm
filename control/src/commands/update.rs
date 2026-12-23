//! `gladterm update`
use super::{Nothing, Reply};

record! {
    /// A program and the commit from which it was built.
    pub struct Build {
        /// Version number
        pub version: String,
        /// Commit, if known
        pub commit: Option<String>,
    }
}

impl Build {
    /// Read `1.2.3 (0123abcdef)`, as in `gladterm --version`.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        let text = text.strip_prefix("GladTerm ").unwrap_or(text);
        let (version, commit) = match text.split_once(" (") {
            Some((version, rest)) => (version, rest.strip_suffix(')')),
            None => (text, None),
        };
        Self {
            version: version.into(),
            commit: commit.map(Into::into),
        }
    }

    /// Different versions, or the same version from different commits.
    pub fn differs(&self, other: &Self) -> bool {
        self.version != other.version
            || matches!((&self.commit, &other.commit), (Some(a), Some(b)) if a != b)
    }

    fn line(&self) -> String {
        match &self.commit {
            Some(commit) => format!("{} ({commit})", self.version),
            None => self.version.clone(),
        }
    }
}

impl Reply for Build {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.line()
    }
}

record! {
    pub struct Versions {
        /// The running window: version, commit. The window does not know its commit
        pub window: Build,
        /// The installed program on disk: version, commit
        pub installed: Option<Build>,
        /// The running service: version, commit. null if it is too old to tell
        pub service: Option<Build>,
        /// Whether these differ. null if the service is too old to tell
        pub differ: Option<bool>,
        /// Whether GladTerm looks for updates once a day
        pub automatic: bool,
        /// The newer release, if one is known: version, page, dismissed
        pub release: Option<NewRelease>,
    }
}

record! {
    pub struct NewRelease {
        /// Version number
        pub version: String,
        /// Page with the notes and downloads
        pub page: String,
        /// Whether the title bar no longer points it out
        pub dismissed: bool,
    }
}

impl NewRelease {
    fn line(&self) -> String {
        format!("GladTerm {} is available. {}", self.version, self.page)
    }
}

impl Reply for Versions {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let show = |build: &Option<Build>| {
            build
                .as_ref()
                .map_or_else(|| "unknown".into(), Build::line)
        };
        let mut text = format!(
            "Window:    {}\nInstalled: {}\nService:   {}",
            self.window.line(),
            show(&self.installed),
            show(&self.service)
        );
        text += match self.differ {
            Some(true) => {
                "\nThey differ. A running window or service keeps its version until it restarts."
            }
            Some(false) => "",
            None => "\nThe service is older than this command.",
        };
        if !self.automatic {
            text += "\nAutomatic checks are off.";
        }
        match &self.release {
            Some(release) => text += &format!("\n{}", release.line()),
            None => text += "\nNo newer release is known. See update check.",
        }
        text
    }
}

record! {
    pub struct Checked {
        /// The installed version
        pub installed: String,
        /// The newer release or null: version, page, dismissed
        pub release: Option<NewRelease>,
    }
}

impl Reply for Checked {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.release.as_ref().map_or_else(
            || format!("GladTerm {} is up to date.", self.installed),
            NewRelease::line,
        )
    }
}

record! {
    pub struct Notes {
        /// The newer version
        pub version: String,
        /// Page with the notes and downloads
        pub page: String,
        /// Release notes in Markdown
        pub notes: String,
        /// How to update this installation
        pub instructions: String,
        /// Command that updates this installation, for the user to run
        pub command: Option<String>,
    }
}

impl Reply for Notes {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = format!(
            "GladTerm {}\n{}\n\n{}\n\n{}",
            self.version, self.page, self.notes, self.instructions
        );
        if let Some(command) = &self.command {
            text += &format!("\n{command}");
        }
        text
    }
}

commands! {
    "update" "Installed versions and newer releases.";
    window {
        /// Compare the versions of the window, the installed program and the service.
        ///
        /// Also shows a newer release that an earlier check found.
        Status "status" Layout on Nothing -> Versions, covers [] {}

        /// Ask GitHub now whether there is a newer release.
        ///
        /// Works also with automatic checks turned off. The request says nothing
        /// about you or your version. GladTerm never installs an update.
        Check "check" Layout on Nothing -> Checked, covers ["updates.check"] {}

        /// Show the notes of the newer release and how to update.
        ///
        /// Run update check first if none is known.
        Notes "notes" Layout on Nothing -> Notes, covers [] {}

        /// Hide the newer release in the title bar until the next one.
        Dismiss "dismiss" Manage on Nothing -> Nothing, covers [] {
            /// Version to hide, from update status.
            version: String = "VERSION",
        }
    }
    service {
        /// Show the version of the running service.
        ///
        /// Works without a window.
        Service "service" Layout on Nothing -> Build, covers [] {}
    }
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_with_and_without_a_commit() {
        let release = Build::parse("GladTerm 1.0.0-alpha.1 (0123456789ab)\n");
        assert_eq!(release.version, "1.0.0-alpha.1");
        assert_eq!(release.commit.as_deref(), Some("0123456789ab"));
        let bare = Build::parse("1.0.0-alpha.1");
        assert_eq!((bare.version.as_str(), &bare.commit), ("1.0.0-alpha.1", &None));
        // An unknown commit is no evidence of a difference.
        assert!(!release.differs(&bare));
        assert!(release.differs(&Build::parse("1.0.0-alpha.1 (ba9876543210)")));
        assert!(bare.differs(&Build::parse("1.0.0")));
    }

    #[test]
    fn an_old_service_is_unknown_and_not_different() {
        let versions = Versions {
            window: Build::parse("1.0.0"),
            installed: None,
            service: None,
            differ: None,
            automatic: false,
            release: None,
        };
        let text = versions.text();
        assert!(text.contains("Service:   unknown"), "{text}");
        assert!(text.contains("older than this command"), "{text}");
        assert!(!text.contains("differ"), "{text}");
    }
}
