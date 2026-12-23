//! `gladterm host`
use super::{Nothing, Reply, values::table};

record! {
    /// One SSH host.
    pub struct HostInfo {
        /// SSH alias or user@host
        pub host: String,
        /// Whether it is in the saved list
        pub saved: bool,
        /// connected, lost (its terminals wait for a reconnect) or closed
        pub state: String,
        /// Terminals of this host in all windows of this GladTerm process
        pub terminals: usize,
        /// Terminals of this host in the chosen window
        pub here: usize,
    }
}

record! {
    pub struct HostList {
        /// One entry per host: host, saved, state, terminals, here
        pub hosts: Vec<HostInfo>,
    }
}

impl Reply for HostList {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let yes = |value| if value { "yes" } else { "no" }.to_owned();
        let row = |h: &HostInfo| {
            [
                h.state.clone(),
                yes(h.saved),
                h.terminals.to_string(),
                h.host.clone(),
            ]
        };
        table(
            ["STATE", "SAVED", "TERMINALS", "HOST"],
            self.hosts.iter().map(row),
        )
    }
}

record! {
    /// One session of the service on a host.
    pub struct HostSession {
        /// Number of the session on that host
        pub session: u64,
        /// Program in the foreground
        pub program: Option<String>,
        /// Recognized agent
        pub agent: Option<String>,
        /// Whether a window or another client controls it
        pub controlled: bool,
        /// Whether the program has ended
        pub ended: bool,
    }
}

record! {
    pub struct HostSessions {
        /// SSH alias or user@host
        pub host: String,
        /// One entry per session: session, program, agent, controlled, ended
        pub sessions: Vec<HostSession>,
    }
}

impl Reply for HostSessions {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |s: &HostSession| {
            [
                s.session.to_string(),
                match (s.ended, s.controlled) {
                    (true, _) => "ended",
                    (_, true) => "controlled",
                    _ => "detached",
                }
                .into(),
                s.agent.clone().or_else(|| s.program.clone()).unwrap_or_default(),
            ]
        };
        table(
            ["SESSION", "STATE", "PROGRAM"],
            self.sessions.iter().map(row),
        )
    }
}

record! {
    pub struct HostPane {
        /// SSH alias or user@host
        pub host: String,
        /// Number of the pane in this window
        pub pane: u64,
        /// Position of the tab, from 1
        pub tab: usize,
        /// Number of the session on that host
        pub session: u64,
    }
}

impl Reply for HostPane {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.pane.to_string()
    }
}

record! {
    pub struct HostClosed {
        /// SSH alias or user@host
        pub host: String,
        /// Terminals that this window detached. Their programs keep running
        pub detached: usize,
        /// Terminals of this host still open in other windows of this GladTerm process
        pub remaining: usize,
    }
}

impl Reply for HostClosed {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = format!(
            "Disconnected from {}. Detached {} terminals. Their programs keep running.",
            self.host, self.detached
        );
        if self.remaining > 0 {
            text += &format!(
                "\nOther windows still show {}. Use --window N.",
                self.remaining
            );
        }
        text
    }
}

record! {
    /// A remote folder that the desktop has mounted.
    pub struct RemoteFolder {
        /// Local path, for Files
        pub path: String,
        /// SSHFS or SFTP
        pub protocol: String,
        /// Name in the address menu of Files
        pub name: String,
    }
}

record! {
    pub struct RemoteFolders {
        /// One entry per folder: path, protocol, name
        pub folders: Vec<RemoteFolder>,
    }
}

impl Reply for RemoteFolders {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let row = |f: &RemoteFolder| [f.protocol.clone(), f.name.clone(), f.path.clone()];
        table(["PROTOCOL", "NAME", "PATH"], self.folders.iter().map(row))
    }
}

record! {
    pub struct Pairing {
        /// off, starting, waiting (for a device) or connected
        pub sharing: String,
        /// Number of connected devices, at most one per share
        pub devices: u32,
        /// Whether a connected device may type
        pub control: bool,
        /// Whether this computer watches another one that shares
        pub joined: bool,
    }
}

impl Reply for Pairing {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        let mut text = format!("Sharing: {}", self.sharing);
        if self.sharing != "off" {
            text += if self.control {
                "\nA device may type."
            } else {
                "\nRead only."
            };
        }
        text += &format!("\nDevices: {}", self.devices);
        if self.joined {
            text += "\nThis computer is connected to another one.";
        }
        text
    }
}

commands! {
    "host" "SSH hosts, their terminals and the state of pairing.";
    window {
        /// List saved and connected SSH hosts.
        ///
        /// HOST is an alias from ~/.ssh/config or user@host. OpenSSH owns ports,
        /// keys and trust. GladTerm stores no passwords.
        List "list" Layout on Nothing -> HostList, covers ["host.connect"] {}

        /// Connect to a saved host and list its sessions.
        ///
        /// Shows the host in Sessions, like Connect in Settings. The connection
        /// lasts as long as Sessions or a terminal of this host stays open.
        Connect "connect" Manage on Nothing focus -> HostSessions, covers [] {
            /// Saved host.
            host: String = "HOST",
        }

        /// Close the connection of this window to a host.
        ///
        /// Detaches the terminals of the host. Their programs keep running.
        Disconnect "disconnect" Manage on Nothing -> HostClosed, covers [] {
            /// Connected host.
            host: String = "HOST",
            /// Discard drafts in the Chat of these terminals. Without it, drafts stop the command.
            discard_drafts: bool = "--discard-drafts",
        }

        /// Open a terminal on a saved host in a new tab.
        ///
        /// Prints the pane. Connects first if needed.
        Open "open" Manage on Nothing focus -> HostPane, covers [] {
            /// Saved host.
            host: String = "HOST",
            /// Attach this session of the host instead of starting a program. See host connect.
            attach: Option<u64> = "--attach N",
            /// Attach without control. A session that another client controls always opens this way.
            watch: bool = "--watch",
            /// Absolute folder on the host.
            cwd: Option<String> = "--cwd DIR",
            /// Program and arguments. Default: the shell of the host.
            argv: Vec<String> = "-- COMMAND ...",
        }

        /// Save a new host. It does not connect.
        Add "add" Manage on Nothing -> Nothing, covers [] {
            /// SSH alias or user@host that logs in with a key.
            host: String = "HOST",
            /// GladTerm socket on the host. Default: the usual path for your user ID.
            socket: Option<String> = "--socket PATH",
        }

        /// Change the GladTerm socket of a saved host.
        ///
        /// Refused while terminals of the host are open. To rename a host, add the
        /// new name and remove the old one.
        Set "set" Manage on Nothing -> Nothing, covers [] {
            /// Saved host.
            host: String = "HOST",
            /// GladTerm socket on the host.
            socket: String = "--socket PATH",
        }

        /// Remove a host from the saved list.
        ///
        /// Open terminals stay connected.
        Remove "remove" Manage on Nothing -> Nothing, covers [] {
            /// Saved host.
            host: String = "HOST",
        }

        /// List remote folders that this desktop has mounted.
        ///
        /// Files opens a remote folder through a mount (SSHFS or SFTP), like the
        /// address menu of Files. It does not connect to anything.
        Folders "folders" Layout on Nothing -> RemoteFolders, covers [] {}

        /// Show whether a phone or computer is paired.
        ///
        /// Covers Settings > Hosts of this desktop, not gladterm share in a
        /// terminal. Codes and addresses are never shown. GladTerm does not know
        /// the names of devices. Pair and disconnect devices in Settings.
        Pairing "pairing" Layout on Nothing -> Pairing, covers [] {}
    }
    service {}
    launcher {}
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        commands::{Code, Parsed, find, parse},
        permission::Level,
    };

    fn read(name: &str, words: &[&str]) -> Result<Parsed, crate::commands::Failure> {
        let words: Vec<_> = words.iter().map(|&w| w.to_owned()).collect();
        parse(find(name).unwrap(), &words)
    }

    #[test]
    fn a_remote_folder_stays_as_typed() {
        let words = ["lab", "--cwd", "/srv", "--", "make", "-j"];
        let call = read("host open", &words).unwrap().call;
        assert_eq!(call.args["cwd"], "/srv");
        assert_eq!(call.args["argv"], serde_json::json!(["make", "-j"]));
        let call = read("host open", &["lab", "--cwd", "src"]).unwrap().call;
        assert_eq!(call.args["cwd"], "src");
    }

    #[test]
    fn a_change_needs_the_host_and_the_socket() {
        for (name, words) in [
            ("host add", &[][..]),
            ("host set", &["lab"]),
            ("host remove", &[]),
            ("host connect", &["a", "b"]),
        ] {
            assert_eq!(read(name, words).unwrap_err().code, Code::Usage, "{name}");
        }
    }

    #[test]
    fn everything_that_reaches_or_changes_a_host_asks() {
        for spec in GROUP.commands() {
            let shows = ["list", "folders", "pairing"].contains(&spec.command);
            assert_eq!(spec.level == Level::Layout, shows, "{}", spec.name());
            assert!(shows || spec.level == Level::Manage, "{}", spec.name());
        }
    }

    #[test]
    fn an_empty_list_keeps_its_heading() {
        assert_eq!(
            HostList { hosts: vec![] }.text(),
            "STATE  SAVED  TERMINALS  HOST"
        );
    }
}
