//! The syntax in which a group defines its commands. See `pane.rs`.

/// Define a group. Each command becomes a variant of `InWindow`, `InService` or
/// `InLauncher`, so that the compiler asks for its handler.
///
/// ```text
/// /// Summary of one line.
/// ///
/// /// Details for --help.
/// Variant "name" LEVEL on OBJECT [focus] -> REPLY, covers ["action.id"] {
///     /// Help of the argument.
///     key: TYPE = "--option VALUE",
/// }
/// ```
macro_rules! commands {
    (
        $group:literal $summary:literal;
        window { $($window:tt)* }
        service { $($service:tt)* }
        launcher { $($launcher:tt)* }
    ) => {
        pub const GROUP: $crate::commands::Group = $crate::commands::Group {
            name: $group,
            summary: $summary,
            parts: [InWindow::SPECS, InService::SPECS, InLauncher::SPECS],
            #[cfg(test)]
            exceptions: include_str!(concat!(
                env!("CARGO_MANIFEST_DIR"), "/src/commands/exceptions/", $group, ".txt"
            )),
        };
        requests! { InWindow Window $group $($window)* }
        requests! { InService Service $group $($service)* }
        requests! { InLauncher Launcher $group $($launcher)* }
    };
}

macro_rules! requests {
    ($name:ident $place:ident $group:literal $(
        $(#[doc = $help:literal])+
        $variant:ident $command:literal $level:ident on $object:ident $($focus:ident)?
            -> $reply:ty, covers [$($covers:literal),* $(,)?] {
            $($(#[doc = $about:literal])+ $key:ident: $ty:ty = $syntax:literal,)*
        }
    )*) => {
        #[derive(Debug)]
        pub enum $name {
            $($(#[doc = $help])+ $variant { $($(#[doc = $about])+ $key: $ty,)* },)*
        }

        impl $name {
            pub const SPECS: &'static [$crate::commands::Spec] = &[$($crate::commands::Spec {
                group: $group,
                command: $command,
                help: concat!($($help, "\n"),+),
                args: &[$($crate::commands::Arg {
                    key: stringify!($key),
                    syntax: $syntax,
                    help: concat!($($about),+),
                    kind: <$ty as $crate::commands::Value>::KIND,
                    shape: <$ty as $crate::commands::Value>::SHAPE,
                },)*],
                place: $crate::commands::Place::$place,
                level: $crate::permission::Level::$level,
                object: $crate::commands::Object::$object,
                focus: requests!(@focus $($focus)?),
                covers: &[$($covers),*],
                fields: <$reply as $crate::commands::Fields>::FIELDS,
                show: |value| {
                    serde_json::from_value::<$reply>(value)
                        .map(|reply| $crate::commands::Reply::text(&reply))
                        .map_err(|e| e.to_string())
                },
                problem: |value| {
                    let reply = <$reply as serde::Deserialize>::deserialize(value).ok()?;
                    $crate::commands::Reply::problem(&reply)
                },
            },)*];

            /// The arguments must be complete, see `Spec::complete`.
            pub(super) fn parse(
                command: &str,
                args: &serde_json::Map<String, serde_json::Value>,
            ) -> Option<Result<Self, $crate::commands::Failure>> {
                $(if command == $command {
                    #[derive(serde::Deserialize)]
                    struct Args { $($key: $ty,)* }
                    return Some(
                        serde_json::from_value(serde_json::Value::Object(args.clone()))
                            .map(|Args { $($key,)* }| Self::$variant { $($key,)* })
                            .map_err(|e| $crate::commands::Failure::usage(e.to_string())),
                    );
                })*
                let _ = (command, args);
                None
            }
        }
    };
    (@focus focus) => { true };
    (@focus) => { false };
}

/// Define the names that an argument accepts.
#[allow(unused_macros)]
macro_rules! choices {
    ($(#[$meta:meta])* pub enum $name:ident { $($(#[$attr:meta])* $variant:ident $text:literal,)+ }) => {
        $(#[$meta])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
        pub enum $name { $($(#[$attr])* #[serde(rename = $text)] $variant,)+ }

        impl $crate::commands::Value for $name {
            const KIND: $crate::commands::Kind =
                $crate::commands::Kind::Choice(&[$($text),+]);
        }

        impl $name {
            /// Each choice with its name.
            pub const NAMES: &'static [(Self, &'static str)] = &[$((Self::$variant, $text)),+];
        }
    };
}

/// Define a record of a result. The comments document its JSON fields.
macro_rules! record {
    ($(#[$meta:meta])* pub struct $name:ident {
        $($(#[doc = $help:literal])+ $(#[serde($($serde:tt)+)])? pub $key:ident: $ty:ty,)+
    }) => {
        $(#[$meta])*
        #[derive(Debug, serde::Serialize, serde::Deserialize)]
        pub struct $name {
            $($(#[doc = $help])+ $(#[serde($($serde)+)])? pub $key: $ty,)+
        }

        impl $crate::commands::Fields for $name {
            const FIELDS: &'static [(&'static str, &'static str)] =
                &[$((stringify!($key), concat!($($help),+)),)+];
        }
    };
}
