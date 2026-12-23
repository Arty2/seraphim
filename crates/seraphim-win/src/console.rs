//! Reading a line at the console without showing what's typed (a password).

use std::io::{self, BufRead as _, Write as _};

use windows::Win32::System::Console::{
    CONSOLE_MODE, ENABLE_ECHO_INPUT, GetConsoleMode, GetStdHandle, STD_INPUT_HANDLE, SetConsoleMode,
};

/// Shows `prompt` on standard error and reads one line from the console with echo off.
///
/// # Errors
/// When standard input isn't a console (redirected), or reading fails.
pub fn read_hidden(prompt: &str) -> io::Result<String> {
    // SAFETY: GetStdHandle takes a constant and returns a handle owned by the process
    // (not closed here).
    let handle = unsafe { GetStdHandle(STD_INPUT_HANDLE) }.map_err(io::Error::other)?;
    let mut mode = CONSOLE_MODE::default();
    // SAFETY: `handle` is this process's standard input; `mode` is a valid out pointer.
    // Fails when input isn't a console, which is reported, not worked around.
    unsafe { GetConsoleMode(handle, &mut mode) }.map_err(io::Error::other)?;
    let mut err = io::stderr().lock();
    write!(err, "{prompt}")?;
    err.flush()?;
    // SAFETY: the same console handle; only the echo flag changes, restored below.
    unsafe { SetConsoleMode(handle, mode & !ENABLE_ECHO_INPUT) }.map_err(io::Error::other)?;
    let mut line = String::new();
    let read = io::stdin().lock().read_line(&mut line);
    // SAFETY: as above, putting back the mode read at the start.
    let _ = unsafe { SetConsoleMode(handle, mode) };
    // The Enter typed wasn't echoed either.
    writeln!(err)?;
    read?;
    Ok(line.trim_end_matches(['\r', '\n']).to_owned())
}
