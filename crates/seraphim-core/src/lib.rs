//! Seraphim's logic without FFI: settings, layout maths, EDID, profiles.
//!
//! Nothing in this crate calls Windows APIs; that all lives in `seraphim-win`.
//! See `docs/architecture.md` for how the modules fit together.

pub mod animation;
pub mod audio;
pub mod backoff;
pub mod camera_effects;
pub mod charuco;
pub mod clicks;
pub mod control;
pub mod crash;
pub mod ddc;
pub mod ddc_guard;
pub mod ddc_read;
pub mod demo;
pub mod duplicate;
pub mod edges;
pub mod edid;
pub mod filetype;
pub mod filewatch;
pub mod findmouse;
pub mod focus;
pub mod gamut;
pub mod glyphs;
pub mod grace;
pub mod history;
pub mod join;
pub mod keymap;
pub mod layout;
pub mod leaving;
pub mod links;
pub mod locks;
pub mod logcap;
pub mod model;
pub mod mp4;
pub mod music;
pub mod output_wake;
pub mod paths;
pub mod pattern_files;
pub mod patterns;
pub mod pixels;
pub mod pjlink;
pub mod placement;
pub mod playlist;
pub mod pointer;
pub mod profiles;
pub mod projector;
pub mod published;
pub mod rate;
pub mod remote;
pub mod resizing;
pub mod search;
pub mod settings;
pub mod shortcut;
pub mod show;
pub mod sounds;
pub mod staging;
pub mod subtitles;
pub mod tomlfile;
pub mod update;
pub mod usage;
pub mod vendors;
pub mod video;
pub mod video_sync;
pub mod virtuals;
pub mod winactions;

/// The app's version, shown in the toolbar and on the About page.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
