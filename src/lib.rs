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
//! No file, clipboard, history or network output occurs.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod image;

#[cfg(windows)]
pub mod windows;
