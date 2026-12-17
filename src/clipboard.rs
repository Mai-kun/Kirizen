//! Immediate Windows clipboard publication. The registered privacy marker opts
//! out of Windows clipboard history and sync. Other processes can still read it.

use crate::image::{ImageView, Layout, MAX_LIVE_BYTES};
use std::{fmt, ptr::null_mut, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::{GetLastError, GlobalFree, HGLOBAL, HWND, SetLastError},
    Graphics::Gdi::BITMAPINFOHEADER,
    System::{
        DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, RegisterClipboardFormatW,
            SetClipboardData,
        },
        Memory::{GMEM_MOVEABLE, GMEM_ZEROINIT, GlobalAlloc, GlobalLock, GlobalUnlock},
    },
    UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE},
};
use windows_sys::w;

const CF_DIB: u32 = 8; // winuser.h, avoids enabling all Ole bindings
const HEADER: usize = size_of::<BITMAPINFOHEADER>();
const _: () = assert!(HEADER == 40);
const MARKER: usize = 1;

/// Numeric values are Win32 errors where available. Zero can indicate that
/// the API reported no extended error.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ClipboardFailure {
    InvalidPayload,
    BudgetExceeded,
    Allocation(u32),
    Lock(u32),
    Unlock(u32),
    RegisterMarker(u32),
    Window(u32),
    Unavailable(u32),
    Empty(u32),
    SetMarker(u32),
    SetImage(u32),
    Close(u32),
    Destroy(u32),
    Free(u32),
}

use ClipboardFailure as Failure;

/// Transfer refers to the image. Never automatically retry an AfterTransfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardError {
    /// SetMarker and SetImage failures occur after clearing the previous data.
    BeforeTransfer {
        cause: Failure,
        cleanup: Option<Failure>,
    },
    /// Windows owns the image. Its availability to readers is uncertain.
    AfterTransfer { cleanup: Failure },
}

impl fmt::Display for ClipboardError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "clipboard publication error ({self:?})")
    }
}

impl std::error::Error for ClipboardError {}

fn extent(layout: Layout) -> Result<(usize, usize), Failure> {
    // The checked source extent bounds both positive dimensions to i32.
    let stride = (layout.width() as usize)
        .checked_mul(3)
        .and_then(|n| n.checked_next_multiple_of(4))
        .ok_or(Failure::InvalidPayload)?;
    let size = stride
        .checked_mul(layout.height() as usize)
        .and_then(|n| n.checked_add(HEADER))
        .ok_or(Failure::InvalidPayload)?;
    let live = layout
        .byte_len()
        .checked_add(size)
        .and_then(|n| n.checked_add(MARKER))
        .ok_or(Failure::InvalidPayload)?;
    if live > MAX_LIVE_BYTES {
        return Err(Failure::BudgetExceeded);
    }
    Ok((stride, size))
}

// The supplied extent is zero-initialized, including all unused header fields
// and DWORD row padding. A positive height denotes bottom-up BI_RGB.
fn write_dib(image: ImageView<'_>, stride: usize, dst: &mut [u8]) {
    let layout = image.layout();
    let (header, pixels) = dst.split_at_mut(HEADER);
    header[..4].copy_from_slice(&(HEADER as u32).to_le_bytes());
    header[4..8].copy_from_slice(&layout.width().to_le_bytes());
    header[8..12].copy_from_slice(&layout.height().to_le_bytes());
    header[12..14].copy_from_slice(&1u16.to_le_bytes());
    header[14..16].copy_from_slice(&24u16.to_le_bytes());
    header[20..24].copy_from_slice(&(pixels.len() as u32).to_le_bytes());
    let rows = image.bytes().chunks_exact(layout.stride()).rev();
    for (src, row) in rows.zip(pixels.chunks_exact_mut(stride)) {
        let bgr = &mut row[..layout.width() as usize * 3];
        for (input, output) in src
            .as_chunks::<4>()
            .0
            .iter()
            .zip(bgr.as_chunks_mut::<3>().0)
        {
            if image.has_alpha() {
                let a = u32::from(input[3]);
                for i in 0..3 {
                    output[i] = ((u32::from(input[i]) * a + 255 * (255 - a) + 127) / 255) as u8;
                }
            } else {
                output.copy_from_slice(&input[..3]);
            }
        }
    }
}

#[derive(Default)]
struct Session {
    text: bool,
    image: HGLOBAL,
    marker: HGLOBAL,
    window: HWND,
    open: bool,
    #[cfg(test)]
    fault: Option<Failure>,
}

impl Session {
    fn prepare(&mut self, image: ImageView<'_>) -> Result<(), Failure> {
        let (stride, size) = extent(image.layout())?;
        #[cfg(test)]
        if let Some(error @ Failure::Allocation(_)) = self.fault {
            return Err(error);
        }
        self.allocate(size, |bytes| write_dib(image, stride, bytes))
    }
    fn allocate(&mut self, size: usize, fill: impl FnOnce(&mut [u8])) -> Result<(), Failure> {
        // SAFETY: Both allocations are movable and exclusively owned until
        // transferred. The locked zeroed block covers the checked slice extent.
        // The borrow ends before unlocking. No pointer survives the call.
        unsafe {
            self.image = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size);
            if self.image.is_null() {
                return Err(Failure::Allocation(GetLastError()));
            }
            #[cfg(test)]
            if let Some(error @ Failure::Lock(_)) = self.fault {
                return Err(error);
            }
            let bits = GlobalLock(self.image);
            if bits.is_null() {
                return Err(Failure::Lock(GetLastError()));
            }
            fill(std::slice::from_raw_parts_mut(bits.cast(), size));
            // A final unlock returns zero on success and clears last error.
            SetLastError(0);
            let locked = GlobalUnlock(self.image);
            let code = GetLastError();
            if locked != 0 || code != 0 {
                return Err(Failure::Unlock(code));
            }
            self.marker = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, MARKER);
            if self.marker.is_null() {
                return Err(Failure::Allocation(GetLastError()));
            }
        }
        #[cfg(test)]
        if let Some(error @ Failure::Window(_)) = self.fault {
            return Err(error);
        }
        // SAFETY: Built-in STATIC class, message-only parent, no user pointers.
        // The owner window lives on this thread until after CloseClipboard.
        unsafe {
            self.window = CreateWindowExW(
                0,
                w!("STATIC"),
                null_mut(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null_mut(),
            );
            if self.window.is_null() {
                return Err(Failure::Window(GetLastError()));
            }
        }
        Ok(())
    }

    fn open(&mut self) -> Result<(), Failure> {
        // SAFETY: prepare created a live owner on the calling thread.
        unsafe {
            let mut retries = 3;
            while OpenClipboard(self.window) == 0 {
                if retries == 0 {
                    return Err(Failure::Unavailable(GetLastError()));
                }
                retries -= 1;
                thread::sleep(Duration::from_millis(5));
            }
            self.open = true;
        }
        Ok(())
    }

    fn transfer(&mut self) -> Result<(), Failure> {
        // SAFETY: Constant, nul-terminated UTF-16 format name.
        let format = unsafe {
            let id = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            if id == 0 {
                return Err(Failure::RegisterMarker(GetLastError()));
            }
            id
        };
        self.open()?;
        // SAFETY: A valid owner holds the clipboard open. submit supplies two
        // distinct unlocked, movable allocations and disarms each on success.
        unsafe {
            if EmptyClipboard() == 0 {
                return Err(Failure::Empty(GetLastError()));
            }
            self.submit(format, |id, block| {
                if SetClipboardData(id, block).is_null() {
                    Err(GetLastError())
                } else {
                    Ok(())
                }
            })
        }
    }

    // Each successful call transfers ownership independently. Only the marker
    // may remain on the clipboard when image publication fails.
    fn submit(
        &mut self,
        format: u32,
        mut set: impl FnMut(u32, HGLOBAL) -> Result<(), u32>,
    ) -> Result<(), Failure> {
        set(format, self.marker).map_err(Failure::SetMarker)?;
        self.marker = null_mut();
        set(
            if self.text {
                13 /* CF_UNICODETEXT */
            } else {
                CF_DIB
            },
            self.image,
        )
        .map_err(Failure::SetImage)?;
        self.image = null_mut();
        Ok(())
    }

    fn cleanup(&mut self) -> Option<Failure> {
        #[cfg(test)]
        if let Some(error @ Failure::Close(_)) = self.fault.take() {
            return Some(error); // interrupt explicit cleanup to exercise Drop
        }
        let mut first = None;
        // SAFETY: All resources remain on the opening thread. Release only
        // live handles. GlobalFree also permits a locked block on unwind.
        // Continue cleanup on error and retain the first failure.
        unsafe {
            if self.open {
                if CloseClipboard() == 0 {
                    first = Some(Failure::Close(GetLastError()));
                }
                self.open = false;
            }
            if !self.window.is_null() {
                if DestroyWindow(self.window) == 0 {
                    first.get_or_insert(Failure::Destroy(GetLastError()));
                }
                self.window = null_mut();
            }
            for block in [&mut self.image, &mut self.marker] {
                if !block.is_null() {
                    *block = GlobalFree(*block);
                    if !block.is_null() {
                        first.get_or_insert(Failure::Free(GetLastError()));
                    }
                }
            }
        }
        first
    }

    fn run(mut self, image: ImageView<'_>) -> Result<[u64; 3], ClipboardError> {
        #[cfg(feature = "timing")]
        let start = std::time::Instant::now();
        let prepared = self.prepare(image);
        #[cfg(feature = "timing")]
        let ready = std::time::Instant::now();
        let result = prepared.and_then(|_| self.transfer());
        #[cfg(feature = "timing")]
        let sent = std::time::Instant::now();
        self.finish(result)?;
        #[cfg(feature = "timing")]
        let times = [ready - start, sent - ready, sent.elapsed()].map(|d| d.as_nanos() as u64);
        #[cfg(not(feature = "timing"))]
        let times = [0; 3];
        Ok(times)
    }

    fn finish(&mut self, result: Result<(), Failure>) -> Result<(), ClipboardError> {
        let cleanup = self.cleanup();
        if let Err(cause) = result {
            return Err(ClipboardError::BeforeTransfer { cause, cleanup });
        }
        if let Some(cleanup) = cleanup {
            return Err(ClipboardError::AfterTransfer { cleanup });
        }
        Ok(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// Immediate Unicode text, with the same exclusion marker and ownership rules.
pub fn publish_text(text: &str) -> Result<(), ClipboardError> {
    let mut session = Session {
        text: true,
        ..Default::default()
    };
    let result = if text.is_empty() || text.len() > 1024 * 1024 || text.contains('\0') {
        Err(Failure::InvalidPayload)
    } else {
        let size = (text.encode_utf16().count() + 1) * 2;
        session
            .allocate(size, |out| {
                for (dest, u) in out
                    .as_chunks_mut::<2>()
                    .0
                    .iter_mut()
                    .zip(text.encode_utf16().chain([0]))
                {
                    dest.copy_from_slice(&u.to_le_bytes());
                }
            })
            .and_then(|_| session.transfer())
    };
    session.finish(result)
}

/// Replace the Windows clipboard with an opaque 24-bit CF_DIB from a checked view.
/// Pass the owned crop's view after closing the source. This synchronous operation
/// attempts OpenClipboard up to four times with 5 ms between failures. Native
/// calls have no deadline. Cancellation is only supported before entering.
/// Failure after EmptyClipboard can leave the clipboard empty or marker-only.
pub fn publish(image: ImageView<'_>) -> Result<(), ClipboardError> {
    Session::default().run(image).map(|_| ())
}

/// Regression instrumentation. Nanoseconds for preparation including window
/// creation, publication including marker registration, and cleanup.
#[cfg(feature = "timing")]
pub fn publish_timed(image: ImageView<'_>) -> Result<[u64; 3], ClipboardError> {
    Session::default().run(image)
}

/// Prepare the actual resources and release them without any clipboard calls.
/// The middle field is always zero because publication was not attempted.
#[cfg(feature = "timing")]
pub fn prepare_timed(image: ImageView<'_>) -> Result<[u64; 3], ClipboardError> {
    let mut session = Session::default();
    let start = std::time::Instant::now();
    let result = session.prepare(image);
    let ready = std::time::Instant::now();
    let cleanup = session.cleanup();
    if let Err(cause) = result {
        return Err(ClipboardError::BeforeTransfer { cause, cleanup });
    }
    if let Some(cause) = cleanup {
        return Err(ClipboardError::BeforeTransfer {
            cause,
            cleanup: None,
        });
    }
    Ok([
        (ready - start).as_nanos() as u64,
        0,
        ready.elapsed().as_nanos() as u64,
    ])
}

/// Guard destructive tests against the interactive user's window station.
#[cfg(any(test, feature = "timing"))]
#[doc(hidden)]
pub fn isolated_test_station() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{
        GetProcessWindowStation, GetUserObjectInformationW, UOI_NAME,
    };
    let mut name = [0u16; 256];
    let mut needed = 0;
    // SAFETY: The borrowed process station remains open. The buffer length
    // is in bytes and both out pointers are valid through this synchronous call.
    let ok = unsafe {
        let station = GetProcessWindowStation();
        !station.is_null()
            && GetUserObjectInformationW(
                station,
                UOI_NAME,
                name.as_mut_ptr().cast(),
                size_of_val(&name) as u32,
                &mut needed,
            ) != 0
    };
    ok && name
        .iter()
        .copied()
        .take("KirizenFixture_".len())
        .eq("KirizenFixture_".encode_utf16())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pixel() -> ImageView<'static> {
        ImageView::new(Layout::packed(1, 1).unwrap(), &[1, 2, 3, 0]).unwrap()
    }

    #[test]
    fn exact_bottom_up_bgr_and_zero_padding() {
        let data = [
            1, 2, 3, 255, 4, 5, 6, 9, 47, 63, 255, 7, 8, 9, 0, 10, 11, 12, 4, 61, 62, 63,
        ];
        let layout = Layout::new(2, 2, 11).unwrap();
        let view = ImageView::new(layout, &data).unwrap();
        let (stride, size) = extent(layout).unwrap();
        let mut bytes = vec![0; size];
        write_dib(view, stride, &mut bytes);
        assert_eq!(
            &bytes[..16],
            &[40, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0]
        );
        assert_eq!(bytes[20], 16);
        assert_eq!(
            &bytes[40..],
            &[7, 8, 9, 10, 11, 12, 0, 0, 1, 2, 3, 4, 5, 6, 0, 0]
        );
        let mut one = [0; 44];
        write_dib(pixel(), 4, &mut one);
        assert_eq!(&one[40..], &[1, 2, 3, 0]);
    }

    #[test]
    fn read_back_unpublished_global_memory() {
        // Three padding bytes per DIB row and two per source row.
        let rows = [
            1, 2, 3, 0, 4, 5, 6, 9, 7, 8, 9, 13, 61, 62, 10, 11, 12, 255, 13, 14, 15, 22, 16, 17,
            18, 99, 63, 64,
        ];
        let view = ImageView::new(Layout::new(3, 2, 14).unwrap(), &rows).unwrap();
        let mut session = Session::default();
        session.prepare(view).unwrap();
        let mut raw = [0u8; 64];
        // SAFETY: prepare retained ownership of this unlocked block. Check
        // its actual capacity and copy to disjoint storage before unlocking.
        unsafe {
            use windows_sys::Win32::System::Memory::GlobalSize;
            assert!(GlobalSize(session.image) >= raw.len());
            let ptr = GlobalLock(session.image);
            assert!(!ptr.is_null());
            std::ptr::copy_nonoverlapping(ptr.cast(), raw.as_mut_ptr(), raw.len());
            SetLastError(0);
            let locked = GlobalUnlock(session.image);
            let code = GetLastError();
            assert_eq!((locked, code), (0, 0));
        }
        assert_eq!(session.cleanup(), None);
        assert_eq!(
            &raw[..16],
            &[40, 0, 0, 0, 3, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0]
        );
        assert_eq!(raw[20], 24);
        assert_eq!(
            &raw[40..],
            &[
                10, 11, 12, 13, 14, 15, 16, 17, 18, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 0, 0, 0
            ]
        );
    }

    #[test]
    fn combined_budget_and_allocation_failure() {
        let layout = |stride| Layout::new(1, 1, stride).unwrap();
        assert_eq!(extent(layout(MAX_LIVE_BYTES - 45)), Ok((4, 44)));
        assert_eq!(
            extent(layout(MAX_LIVE_BYTES - 44)),
            Err(Failure::BudgetExceeded)
        );
        for cause in [Failure::Allocation(8), Failure::Lock(8), Failure::Window(8)] {
            let mut session = Session {
                fault: Some(cause),
                ..Default::default()
            };
            assert_eq!(session.prepare(pixel()), Err(cause));
            assert_eq!(session.cleanup(), None);
            assert!(
                session.image.is_null() && session.marker.is_null() && session.window.is_null()
            );
        }
    }

    #[test]
    fn simulated_handoff_with_failed_cleanup_never_reclaims_image() {
        let cleanup = Failure::Close(5);
        let mut source = Session {
            fault: Some(cleanup),
            ..Default::default()
        };
        source.prepare(pixel()).unwrap();
        let mut receiver = Session::default();
        let result = source.submit(9999, |format, block| {
            match format {
                9999 => receiver.marker = block,
                CF_DIB => receiver.image = block,
                _ => return Err(8),
            }
            Ok(())
        });
        assert_eq!(
            source.finish(result),
            Err(ClipboardError::AfterTransfer { cleanup })
        );
        assert!(source.marker.is_null() && source.image.is_null());
        drop(source);
        assert!(!receiver.marker.is_null() && !receiver.image.is_null());
        assert_eq!(receiver.cleanup(), None);
    }

    #[test]
    fn marker_and_image_rejection_preserve_ownership() {
        for reject in [9_999, CF_DIB] {
            let mut session = Session::default();
            session.prepare(pixel()).unwrap();
            // This guard owns the marker after synthetic acceptance. Neither
            // branch invokes clipboard APIs, even on unexpected success.
            let mut accepted = Session::default();
            let result = session.submit(9_999, |id, block| {
                if id == reject {
                    return Err(8);
                }
                accepted.marker = block;
                Ok(())
            });
            let stage = if reject == CF_DIB {
                Failure::SetImage(8)
            } else {
                Failure::SetMarker(8)
            };
            assert_eq!(result, Err(stage));
            assert_eq!(session.marker.is_null(), reject == CF_DIB);
            assert!(!session.image.is_null());
            assert_eq!(session.cleanup(), None);
            assert_eq!(accepted.cleanup(), None);
        }
    }

    #[test]
    #[ignore = "temporarily opens and closes the clipboard without reading or changing it"]
    fn contention() {
        let mut holder = Session::default();
        holder.prepare(pixel()).unwrap();
        holder.open().unwrap();
        let blocked = thread::spawn(|| {
            let mut other = Session::default();
            other.prepare(pixel()).unwrap();
            let result = other.open();
            assert_eq!(other.cleanup(), None);
            result
        })
        .join()
        .unwrap();
        assert_eq!(holder.cleanup(), None);
        assert!(matches!(blocked, Err(Failure::Unavailable(_))));
    }

    #[test]
    #[ignore = "requires a private KirizenFixture_ window station"]
    fn isolated_failures() {
        assert!(isolated_test_station());
        let cleanup = Failure::Close(5);
        let session = Session {
            fault: Some(cleanup),
            ..Default::default()
        };
        assert_eq!(
            session.run(pixel()),
            Err(ClipboardError::AfterTransfer { cleanup })
        );
        publish(pixel()).unwrap(); // previous Drop released the clipboard
    }
}
