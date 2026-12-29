//! Every Windows API call Seraphim makes lives in this crate, so `unsafe` code stays in
//! one place (docs/architecture.md). Seraphim is Windows-only.

#[cfg(not(windows))]
compile_error!("seraphim-win only builds for Windows targets");

pub mod apply;
pub mod audio;
pub mod camera_effects;
pub mod capture;
pub mod console;
pub mod control;
pub mod crash;
pub mod credentials;
pub mod ddc;
pub mod display;
pub mod dll;
pub mod edges;
pub mod findmouse;
pub mod freeze;
mod hook_thread;
pub mod instance;
mod job;
pub mod leaving;
pub mod live;
pub mod maximize;
pub mod media;
pub mod music_stream;
pub mod network;
pub mod noise_audio;
pub mod os;
pub mod overlap;
pub mod overlay;
pub mod pattern;
pub mod pointer;
pub mod shell;
pub mod snap;
pub mod sound;
pub mod sync_audio;
pub mod tls;
pub mod update;
pub mod usage;
pub mod video;
pub mod volume_keys;
pub mod watcher;
pub mod winlist;

/// A native window handle, as an integer so callers don't need the `windows` crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hwnd(pub isize);
