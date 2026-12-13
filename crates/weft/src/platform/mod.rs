//! Command execution and terminal modes for the block shell.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub use unix::{columns, command, enter_raw, home, is_interactive};
#[cfg(windows)]
pub use windows::{columns, command, enter_raw, home, is_interactive};
