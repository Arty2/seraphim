//! Every Windows API call Seraphim makes lives in this crate, so `unsafe` code stays in
//! one place (PLAN.md §3).
//!
//! On other operating systems the same functions exist as harmless stubs, so the UI crate
//! can be built and looked at anywhere. Only Windows builds are shipped.

pub mod os;
pub mod shell;

/// A native window handle, as an integer so callers don't need the `windows` crate.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hwnd(pub isize);
