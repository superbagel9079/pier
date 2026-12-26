//! The programs Pier runs out of sight: git, npm, curl, Pi itself.

use std::ffi::OsStr;
use std::process::{Command, Output};

/// `program` with no console window: from a windowed app, each one would flash up.
pub fn quiet_command(program: impl AsRef<OsStr>) -> Command {
    #[allow(unused_mut)]
    let mut cmd = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// What a program that failed said: its errors, else its output.
pub fn said(out: &Output) -> String {
    let text = |bytes| String::from_utf8_lossy(bytes).trim().to_owned();
    let errors = text(&out.stderr);
    if errors.is_empty() { text(&out.stdout) } else { errors }
}
