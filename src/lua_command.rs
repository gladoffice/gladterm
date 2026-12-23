//! Shared argv and environment contract for startup.lua and launch adapters.
use mlua::Table;
use std::{ffi::OsString, process::Command};

pub fn build(args: Table, env: Table) -> Result<Command, Box<dyn std::error::Error>> {
    let argv: Vec<OsString> = args.sequence_values().collect::<mlua::Result<_>>()?;
    if argv.is_empty() || argv.len() != args.pairs::<mlua::Value, mlua::Value>().count() {
        return Err("argv must be a non-empty array indexed from 1".into());
    }
    #[cfg(unix)]
    let mut cmd = Command::new(&argv[0]);
    #[cfg(windows)]
    let mut cmd = gladterm_control::program_command(argv[0].as_ref());
    cmd.args(&argv[1..]);
    for pair in env.pairs::<String, OsString>() {
        let (key, value) = pair?;
        if key.is_empty() || key.contains('=') {
            return Err("env keys must be non-empty variable names without '='".into());
        }
        cmd.env(key, value);
    }
    Ok(cmd)
}
