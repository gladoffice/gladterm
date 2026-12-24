//! `gladterm guide`
use super::Reply;

choices! {
    pub enum Topic {
        Settings "settings",
        Shortcuts "shortcuts",
        Themes "themes",
        Lua "lua",
        Plugins "plugins",
        Chat "chat",
        Agents "agents",
        Commands "commands",
    }
}

record! {
    pub struct Guide {
        /// The topic, null for the list of topics
        pub topic: Option<Topic>,
        /// The guide or the list of topics as Markdown
        pub text: String,
    }
}

impl Reply for Guide {
    const FIELDS: &'static [(&'static str, &'static str)] = Self::FIELDS;

    fn text(&self) -> String {
        self.text.trim_end().to_owned()
    }
}

commands! {
    "guide" "The user guide of this version.";
    window {}
    service {}
    launcher {
        /// Print how to change or extend GladTerm.
        ///
        /// Lists the topics without TOPIC. The text belongs to the installed
        /// version and needs no window, service or network.
        Guide "" Layout on Nothing -> Guide, covers [] {
            /// What to read about.
            topic: Option<Topic> = "TOPIC",
        }
    }
}
