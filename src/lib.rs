//! Visible SDR capture and checked top-down BGRX images.
//!
//! Invoke `windows::capture` only for an explicitly authorized request for
//! **all** visible displays. It synchronously validates and freezes the current
//! desktop. Keep the frozen source on the calling thread. Borrow its image for
//! selection, then copy only the chosen rectangle to an owned image.
//!
//! Cancel before calling, or discard the returned source without cropping.
//! Native calls cannot be interrupted through this API. Use explicit close to
//! observe teardown errors. Dropping the source also attempts cleanup.
//! Capture never publishes automatically. Close the frozen source when done,
//! then pass the owned crop's view to each requested output independently.
//! Both clipboard publication and local PNG export block the calling thread.

#![deny(unsafe_op_in_unsafe_fn)]

#[cfg(windows)]
pub mod clipboard;
pub mod export;
pub mod image;
pub mod input;
pub mod naming;
pub mod updates;

#[cfg(target_os = "linux")]
extern crate self as kirizen;
#[cfg(target_os = "linux")]
mod codecs;
#[cfg(target_os = "linux")]
#[path = "../linux/core.rs"]
mod editor;
#[cfg(target_os = "linux")]
mod lasso;
#[cfg(target_os = "linux")]
mod redact;
#[cfg(target_os = "linux")]
mod stitch;

#[cfg(windows)]
pub mod windows;

#[cfg(windows)]
pub mod config;
#[cfg(windows)]
pub mod identity;
#[cfg(windows)]
pub mod integration;
#[cfg(windows)]
pub mod locale;
#[cfg(windows)]
pub mod notice;
#[cfg(windows)]
pub mod picker;
#[cfg(windows)]
#[path = "record/geometry.rs"]
pub mod record_geometry;
#[cfg(windows)]
pub mod smooth;
#[cfg(windows)]
pub mod theme;
#[cfg(windows)]
pub mod tray;
