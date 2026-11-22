//! Platform-independent logic for Seraphim.
//!
//! Nothing in this crate touches Windows APIs, so it builds and tests on any OS.
//! See `PLAN.md` §3 for how the modules fit together.

pub mod paths;
pub mod settings;
pub mod shortcut;

/// The app's version, shown in the toolbar and on the About page.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
