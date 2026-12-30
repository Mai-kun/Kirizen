//! Fresh profiles allow local clipboard history for images and deny cloud sync.
//! Text and unconfigured low-level transfers stay private. Other apps can read live data.

use crate::export::{self, ExportError};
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
use windows_sys::{core::PCWSTR, w};

const CF_DIB: u32 = 8; // winuser.h, avoids enabling all Ole bindings
const CF_HDROP: u32 = 15;
const HEADER: usize = size_of::<BITMAPINFOHEADER>();
const _: () = assert!(HEADER == 40);

#[derive(Clone, Copy, Default)]
struct Policy {
    history: bool,
    cloud: bool,
}

impl Policy {
    // Exclusion is presence-based. Never combine it with the two DWORD flags.
    fn markers(self) -> impl Iterator<Item = (PCWSTR, &'static [u8])> {
        fn flag(enabled: bool) -> &'static [u8] {
            if enabled { &[1, 0, 0, 0] } else { &[0; 4] }
        }
        let (first, second) = if self.history || self.cloud {
            (
                (w!("CanIncludeInClipboardHistory"), flag(self.history)),
                Some((w!("CanUploadToCloudClipboard"), flag(self.cloud))),
            )
        } else {
            (
                (w!("ExcludeClipboardContentFromMonitorProcessing"), &[0][..]),
                None,
            )
        };
        std::iter::once(first).chain(second)
    }

    fn formats(
        self,
        mut register: impl FnMut(PCWSTR) -> Result<u32, u32>,
    ) -> Result<[u32; 2], Failure> {
        let mut formats = [0; 2];
        for ((name, _), id) in self.markers().zip(&mut formats) {
            *id = register(name).map_err(Failure::RegisterMarker)?;
        }
        Ok(formats)
    }
}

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
    RegisterPng(u32),
    EncodePng,
    Window(u32),
    Unavailable(u32),
    Empty(u32),
    SetMarker(u32),
    SetImage(u32),
    SetFile(u32),
    SetBitmapAfterPng(u32),
    Close(u32),
    Destroy(u32),
    Free(u32),
}

use ClipboardFailure as Failure;

/// Transfer refers to the image. Never automatically retry a partial or
/// uncertain transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardError {
    /// SetMarker and SetImage failures occur after clearing the previous data.
    BeforeTransfer {
        cause: Failure,
        cleanup: Option<Failure>,
    },
    /// Windows accepted PNG but rejected the legacy bitmap.
    PartialTransfer {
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

fn extent(layout: Layout, policy: Policy) -> Result<(usize, usize), Failure> {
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
        .and_then(|n| n.checked_add(policy.markers().map(|(_, data)| data.len()).sum()))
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

#[derive(Clone, Copy, Default)]
enum Content {
    #[default]
    Image,
    Text,
    File,
}

#[derive(Default)]
struct Session {
    content: Content,
    image: HGLOBAL,
    png: HGLOBAL,
    policy: Policy,
    markers: [HGLOBAL; 2],
    window: HWND,
    open: bool,
    #[cfg(test)]
    fault: Option<Failure>,
}

impl Session {
    fn prepare_file(&mut self, path: &std::path::Path) -> Result<(), Failure> {
        use std::os::windows::ffi::OsStrExt;
        // DROPFILES (20 bytes), one absolute UTF-16 filename, double NUL.
        // The entire payload is independent of the process and video size.
        let name = path.as_os_str().encode_wide();
        let len = name.clone().count();
        if !path.is_absolute() || len > 32767 || name.clone().any(|c| c == 0) {
            return Err(Failure::InvalidPayload);
        }
        self.content = Content::File;
        self.policy = Policy::default();
        self.allocate(20 + (len + 2) * 2, |out| {
            out[..4].copy_from_slice(&20u32.to_le_bytes()); // pFiles
            out[16..20].copy_from_slice(&1u32.to_le_bytes()); // fWide
            for (dest, c) in out[20..].as_chunks_mut::<2>().0.iter_mut().zip(name) {
                dest.copy_from_slice(&c.to_le_bytes());
            }
        })?;
        // Private policy uses one marker. The second slot requests COPY,
        // never MOVE, from Explorer and other shell paste consumers.
        Self::allocate_block(&mut self.markers[1], 4, |out| {
            out.copy_from_slice(&1u32.to_le_bytes());
        })
    }

    fn prepare(&mut self, image: ImageView<'_>) -> Result<(), Failure> {
        let (stride, size) = extent(image.layout(), self.policy)?;
        #[cfg(test)]
        if let Some(error @ Failure::Allocation(_)) = self.fault {
            return Err(error);
        }
        // Keep ordinary BGRX captures on the single uncompressed path.
        // For straight alpha, prepare both formats before any destructive call.
        if image.has_alpha() {
            let markers: usize = self.policy.markers().map(|(_, data)| data.len()).sum();
            let png =
                export::clipboard_png(image, size + markers).map_err(|error| match error {
                    ExportError::BudgetExceeded => Failure::BudgetExceeded,
                    ExportError::Allocation => Failure::Allocation(0),
                    _ => Failure::EncodePng,
                })?;
            Self::allocate_block(&mut self.png, png.len(), |out| out.copy_from_slice(&png))?;
        }
        self.allocate(size, |bytes| write_dib(image, stride, bytes))
    }

    fn allocate_block(
        block: &mut HGLOBAL,
        size: usize,
        fill: impl FnOnce(&mut [u8]),
    ) -> Result<(), Failure> {
        // SAFETY: Each allocation is movable and exclusively owned until
        // transferred. The locked zeroed block covers the checked slice extent.
        // The borrow ends before unlocking. No pointer survives the call.
        unsafe {
            *block = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, size);
            if block.is_null() {
                return Err(Failure::Allocation(GetLastError()));
            }
            let bits = GlobalLock(*block);
            if bits.is_null() {
                return Err(Failure::Lock(GetLastError()));
            }
            fill(std::slice::from_raw_parts_mut(bits.cast(), size));
            // A final unlock returns zero on success and clears last error.
            SetLastError(0);
            let locked = GlobalUnlock(*block);
            let code = GetLastError();
            if locked != 0 || code != 0 {
                return Err(Failure::Unlock(code));
            }
        }
        Ok(())
    }

    fn allocate(&mut self, size: usize, fill: impl FnOnce(&mut [u8])) -> Result<(), Failure> {
        Self::allocate_block(&mut self.image, size, fill)?;
        #[cfg(test)]
        if let Some(error @ Failure::Lock(_)) = self.fault {
            return Err(error);
        }
        for ((_, data), block) in self.policy.markers().zip(&mut self.markers) {
            Self::allocate_block(block, data.len(), |out| out.copy_from_slice(data))?;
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
            // A recorder publishes once after finalization. Allow a longer
            // shell contention window there without delaying screenshots.
            // Never empty or republish after a transfer has begun.
            let delays: &[u64] = match self.content {
                Content::File => &[5, 10, 20, 40, 80, 100, 100],
                _ => &[5; 3],
            };
            let mut retries = delays.iter();
            while OpenClipboard(self.window) == 0 {
                let Some(&delay) = retries.next() else {
                    return Err(Failure::Unavailable(GetLastError()));
                };
                thread::sleep(Duration::from_millis(delay));
            }
            self.open = true;
        }
        Ok(())
    }

    fn transfer(&mut self) -> Result<(), Failure> {
        // Register every format before taking or clearing the clipboard.
        // SAFETY: Policy supplies only constant, nul-terminated UTF-16 names.
        let mut formats = self.policy.formats(|name| unsafe {
            let id = RegisterClipboardFormatW(name);
            if id == 0 { Err(GetLastError()) } else { Ok(id) }
        })?;
        if matches!(self.content, Content::File) {
            // SAFETY: static, terminated UTF-16 shell format name.
            unsafe {
                formats[1] = RegisterClipboardFormatW(w!("Preferred DropEffect"));
                if formats[1] == 0 {
                    return Err(Failure::RegisterMarker(GetLastError()));
                }
            }
        }
        let png_format = if self.png.is_null() {
            None
        } else {
            // SAFETY: static, nul-terminated UTF-16 registered format name.
            unsafe {
                let id = RegisterClipboardFormatW(w!("PNG"));
                if id == 0 {
                    return Err(Failure::RegisterPng(GetLastError()));
                }
                Some(id)
            }
        };
        self.open()?;
        // SAFETY: A valid owner holds the clipboard open. submit supplies
        // distinct unlocked, movable allocations and disarms each on success.
        unsafe {
            if EmptyClipboard() == 0 {
                return Err(Failure::Empty(GetLastError()));
            }
            self.submit(formats, png_format, |id, block| {
                if SetClipboardData(id, block).is_null() {
                    Err(GetLastError())
                } else {
                    Ok(())
                }
            })
        }
    }

    // Each successful call transfers ownership independently. A later failure
    // can leave just the accepted markers, or markers and PNG.
    fn submit(
        &mut self,
        formats: [u32; 2],
        png_format: Option<u32>,
        mut set: impl FnMut(u32, HGLOBAL) -> Result<(), u32>,
    ) -> Result<(), Failure> {
        for (format, block) in formats.into_iter().zip(&mut self.markers) {
            if !block.is_null() {
                set(format, *block).map_err(Failure::SetMarker)?;
                *block = null_mut();
            }
        }
        // Prefer the lossless image for readers that enumerate available
        // formats. Older bitmap consumers receive the agreed white matte.
        if let Some(id) = png_format {
            set(id, self.png).map_err(Failure::SetImage)?;
            self.png = null_mut();
        }
        set(
            match self.content {
                Content::Text => 13, // CF_UNICODETEXT
                Content::Image => CF_DIB,
                Content::File => CF_HDROP,
            },
            self.image,
        )
        .map_err(|code| {
            if matches!(self.content, Content::File) {
                Failure::SetFile(code)
            } else if png_format.is_some() {
                Failure::SetBitmapAfterPng(code)
            } else {
                Failure::SetImage(code)
            }
        })?;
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
            for block in [&mut self.image, &mut self.png]
                .into_iter()
                .chain(&mut self.markers)
            {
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
        if let Err(cause @ Failure::SetBitmapAfterPng(_)) = result {
            return Err(ClipboardError::PartialTransfer { cause, cleanup });
        }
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
        content: Content::Text,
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

/// Publish a single finalized local recording for immediate file paste.
/// The caller pins the path and preserves its lifetime after this transfer.
pub fn publish_recording(path: &std::path::Path) -> Result<(), ClipboardError> {
    let mut session = Session::default();
    let result = session.prepare_file(path).and_then(|_| session.transfer());
    session.finish(result)
}

/// Replace the Windows clipboard with an opaque 24-bit CF_DIB from a checked view.
/// Straight-alpha inputs also offer a registered PNG preserving visible RGBA.
/// Pass the owned crop's view after closing the source. This synchronous operation
/// attempts OpenClipboard up to four times with 5 ms between failures. Native
/// calls have no deadline. Cancellation is only supported before entering.
/// Failure after EmptyClipboard can leave the clipboard empty, marker-only,
/// or with only the PNG image and privacy markers.
pub fn publish(image: ImageView<'_>) -> Result<(), ClipboardError> {
    publish_with_policy(image, false, false)
}

/// As [`publish`], with explicit requests for Windows clipboard history and
/// device sync. Windows settings and policy govern actual inclusion. Disclose
/// the opaque white DIB fallback before the user chooses to copy a transparent
/// image. Always offer the lossless alpha PNG alongside that fallback.
pub fn publish_with_policy(
    image: ImageView<'_>,
    history: bool,
    cloud: bool,
) -> Result<(), ClipboardError> {
    Session {
        policy: Policy { history, cloud },
        ..Default::default()
    }
    .run(image)
    .map(|_| ())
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
        let (stride, size) = extent(layout, Policy::default()).unwrap();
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

    fn read_block<const N: usize>(block: HGLOBAL) -> [u8; N] {
        let mut raw = [0u8; N];
        // SAFETY: prepare retained ownership of this unlocked block. Check
        // its actual capacity and copy to disjoint storage before unlocking.
        unsafe {
            use windows_sys::Win32::System::Memory::GlobalSize;
            assert!(GlobalSize(block) >= raw.len());
            let ptr = GlobalLock(block);
            assert!(!ptr.is_null());
            std::ptr::copy_nonoverlapping(ptr.cast(), raw.as_mut_ptr(), raw.len());
            SetLastError(0);
            let locked = GlobalUnlock(block);
            let code = GetLastError();
            assert_eq!((locked, code), (0, 0));
        }
        raw
    }

    #[test]
    fn recording_offer_uses_a_private_unicode_file_list_and_copy_effect() {
        let mut session = Session::default();
        for bad in ["clip.mp4", "C:\\bad\0.gif"] {
            assert_eq!(
                session.prepare_file(bad.as_ref()),
                Err(Failure::InvalidPayload)
            );
        }
        let path = r"C:\Запись 1.gif";
        session.prepare_file(path.as_ref()).unwrap();
        let raw = read_block::<54>(session.image);
        assert_eq!(&raw[0..4], &20u32.to_le_bytes());
        assert_eq!(&raw[4..16], &[0; 12]);
        assert_eq!(&raw[16..20], &1u32.to_le_bytes());
        assert!(
            raw[20..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|p| u16::from_le_bytes([p[0], p[1]]))
                .eq(path.encode_utf16().chain([0, 0]))
        );
        assert_eq!(read_block::<1>(session.markers[0]), [0]);
        assert_eq!(read_block::<4>(session.markers[1]), 1u32.to_le_bytes());
        // SAFETY: the session still owns the unlocked DROPFILES allocation.
        // Query it through the shell without opening the system clipboard.
        unsafe {
            use windows_sys::Win32::UI::Shell::DragQueryFileW;
            let mut buffer = [0u16; 260];
            assert_eq!(DragQueryFileW(session.image, u32::MAX, null_mut(), 0), 1);
            let len = DragQueryFileW(session.image, 0, buffer.as_mut_ptr(), buffer.len() as u32);
            assert_eq!(String::from_utf16(&buffer[..len as usize]).unwrap(), path);
        }
        let mut receiver = Session::default();
        let result = session.submit([99, 100], None, |format, block| {
            match format {
                99 => receiver.markers[0] = block,
                100 => receiver.markers[1] = block,
                CF_HDROP => return Err(8),
                _ => unreachable!(),
            }
            Ok(())
        });
        assert_eq!(result, Err(Failure::SetFile(8)));
        assert!(session.markers.iter().all(|block| block.is_null()));
        assert!(!session.image.is_null());
        assert_eq!(session.cleanup(), None);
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
        let raw = read_block::<64>(session.image);
        assert!(session.png.is_null());
        assert_eq!(read_block::<1>(session.markers[0]), [0]);
        assert!(session.markers[1].is_null());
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
    fn image_flags_are_independent_and_preserve_the_opaque_matte() {
        let pixels = [1, 2, 3, 0, 0, 128, 255, 128, 99, 88, 77, 255];
        let image = ImageView::bgra(Layout::packed(3, 1).unwrap(), &pixels).unwrap();
        for (history, cloud) in [(true, false), (false, true), (true, true)] {
            let mut session = Session {
                policy: Policy { history, cloud },
                ..Default::default()
            };
            session.prepare(image).unwrap();
            assert_eq!(read_block::<8>(session.png), *b"\x89PNG\r\n\x1a\n");
            for (block, flag) in session.markers.into_iter().zip([history, cloud]) {
                assert_eq!(read_block::<4>(block), u32::from(flag).to_le_bytes());
            }
            assert_eq!(
                &read_block::<52>(session.image)[40..],
                &[255, 255, 255, 127, 191, 255, 99, 88, 77, 0, 0, 0]
            );
            assert_eq!(session.cleanup(), None);
        }
    }

    fn alpha_fixture() -> ImageView<'static> {
        ImageView::bgra(
            Layout::new(3, 2, 14).unwrap(),
            &[
                17, 18, 19, 0, 0, 128, 255, 128, 99, 88, 77, 255, 13, 14, 30, 20, 10, 255, 4, 5, 6,
                1, 7, 8, 9, 254, 15, 16,
            ],
        )
        .unwrap()
    }

    #[test]
    fn alpha_offer_has_no_hidden_color_padding_or_unchecked_growth() {
        let view = alpha_fixture();
        let encoded = export::clipboard_png(view, 65).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(encoded))
            .read_info()
            .unwrap();
        let mut out = [0; 24];
        let info = reader.next_frame(&mut out).unwrap();
        assert_eq!(
            (info.width, info.height, info.color_type),
            (3, 2, png::ColorType::Rgba)
        );
        assert_eq!(
            out,
            [
                0, 0, 0, 0, 255, 128, 0, 128, 77, 88, 99, 255, 10, 20, 30, 255, 6, 5, 4, 1, 9, 8,
                7, 254
            ]
        );
        reader.finish().unwrap();
        let available = MAX_LIVE_BYTES - view.layout().byte_len();
        assert!(matches!(
            export::clipboard_png(view, available - 1),
            Err(ExportError::BudgetExceeded)
        ));
    }

    #[test]
    fn dense_alpha_exhausts_the_png_budget_before_transfer() {
        // Compare equally sized images under the same remaining byte budget.
        // Reserve headroom as if the DIB were large, without actually allocating
        // hundreds of MiB or opening the interactive clipboard.
        let layout = Layout::packed(129, 97).unwrap();
        let mut data = vec![128; layout.byte_len()];
        let reserved = MAX_LIVE_BYTES - data.len() - 8192;
        let flat = ImageView::bgra(layout, &data).unwrap();
        assert!(export::clipboard_png(flat, reserved).unwrap().len() < 8192);
        let mut state = 0x1234_5678u32;
        for byte in &mut data {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *byte = (state >> 24) as u8;
        }
        let dense = ImageView::bgra(layout, &data).unwrap();
        let (_, dib) = extent(layout, Policy::default()).unwrap();
        let required = export::clipboard_png(dense, dib + 1).unwrap().len();
        assert!(required > 8192);
        assert!(matches!(
            export::clipboard_png(dense, reserved),
            Err(ExportError::BudgetExceeded)
        ));
        let boundary = MAX_LIVE_BYTES - data.len() - required;
        assert_eq!(
            export::clipboard_png(dense, boundary).unwrap().len(),
            required
        );
        assert!(matches!(
            export::clipboard_png(dense, boundary + 1),
            Err(ExportError::BudgetExceeded)
        ));
    }

    #[test]
    fn alpha_failure_stops_at_first_rejection_and_preserves_partial_transfer() {
        for reject in [9_999, 10_000, CF_DIB] {
            let mut session = Session::default();
            session.prepare(alpha_fixture()).unwrap();
            let mut receiver = Session::default();
            let mut calls = Vec::new();
            let result = session.submit([9_999, 0], Some(10_000), |id, block| {
                calls.push(id);
                if id == reject {
                    return Err(8);
                }
                match id {
                    9_999 => receiver.markers[0] = block,
                    10_000 => receiver.png = block,
                    _ => unreachable!(),
                }
                Ok(())
            });
            let expected = [9_999, 10_000, CF_DIB];
            let failed = expected.iter().position(|&id| id == reject).unwrap();
            assert_eq!(calls, &expected[..=failed]);
            assert_eq!(session.png.is_null(), reject == CF_DIB);
            assert_eq!(receiver.png.is_null(), reject != CF_DIB);
            let error = session.finish(result).unwrap_err();
            assert!(session.png.is_null() && session.image.is_null());
            if reject == CF_DIB {
                assert_eq!(
                    error,
                    ClipboardError::PartialTransfer {
                        cause: Failure::SetBitmapAfterPng(8),
                        cleanup: None
                    }
                );
                assert_eq!(read_block::<8>(receiver.png), *b"\x89PNG\r\n\x1a\n");
            } else {
                assert!(matches!(
                    error,
                    ClipboardError::BeforeTransfer { cleanup: None, .. }
                ));
            }
            assert_eq!(receiver.cleanup(), None);
        }
    }

    #[test]
    #[ignore = "fixture controller reads synthetic PNG from a prepared block without clipboard access"]
    fn alpha_prepared() {
        assert_eq!(std::env::var("KIRIZEN_OUTPUT_FIXTURE").as_deref(), Ok("1"));
        let mut session = Session::default();
        session.prepare(alpha_fixture()).unwrap();
        let mut raw = vec![0u8; export::clipboard_png(alpha_fixture(), 65).unwrap().len()];
        // SAFETY: this test owns a prepared, unlocked synthetic block. Copy
        // only its checked PNG extent, ending the borrow before the unlock.
        unsafe {
            use windows_sys::Win32::System::Memory::GlobalSize;
            assert!(GlobalSize(session.png) >= raw.len());
            let ptr = GlobalLock(session.png);
            assert!(!ptr.is_null());
            std::ptr::copy_nonoverlapping(ptr.cast(), raw.as_mut_ptr(), raw.len());
            SetLastError(0);
            assert_eq!(GlobalUnlock(session.png), 0);
            assert_eq!(GetLastError(), 0);
        }
        assert_eq!(session.cleanup(), None);
        let dir = std::path::PathBuf::from(std::env::var_os("KIRIZEN_OUTPUT_DIR").unwrap());
        let mut file = std::fs::File::create_new(dir.join("alpha-offer.png")).unwrap();
        std::io::Write::write_all(&mut file, &raw).unwrap();
    }

    #[test]
    #[ignore = "requires a private KirizenFixture_ window station"]
    fn alpha_transfer() {
        assert_eq!(std::env::var("KIRIZEN_OUTPUT_FIXTURE").as_deref(), Ok("1"));
        assert!(isolated_test_station());
        publish(alpha_fixture()).unwrap();
    }

    #[test]
    fn registration_requires_all_requested_formats() {
        let mut ids = [Ok(9_999), Err(8)].into_iter();
        assert_eq!(
            Policy::default().formats(|_| ids.next().unwrap()),
            Ok([9_999, 0])
        );
        let policy = Policy {
            history: true,
            cloud: false,
        };
        for mut ids in [[Err(8), Ok(10_000)], [Ok(9_999), Err(8)]].map(IntoIterator::into_iter) {
            assert_eq!(
                policy.formats(|_| ids.next().unwrap()),
                Err(Failure::RegisterMarker(8))
            );
        }
    }

    #[test]
    fn combined_budget_and_allocation_failure() {
        let layout = |stride| Layout::new(1, 1, stride).unwrap();
        let flags = Policy {
            history: true,
            cloud: false,
        };
        for (policy, overhead) in [(Policy::default(), 45), (flags, 52)] {
            assert_eq!(
                extent(layout(MAX_LIVE_BYTES - overhead), policy),
                Ok((4, 44))
            );
            assert_eq!(
                extent(layout(MAX_LIVE_BYTES - overhead + 1), policy),
                Err(Failure::BudgetExceeded)
            );
        }
        for cause in [Failure::Allocation(8), Failure::Lock(8), Failure::Window(8)] {
            let mut session = Session {
                policy: flags,
                fault: Some(cause),
                ..Default::default()
            };
            assert_eq!(session.prepare(pixel()), Err(cause));
            assert_eq!(session.cleanup(), None);
            assert!(session.image.is_null() && session.window.is_null());
            assert!(session.markers.iter().all(|block| block.is_null()));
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
        let result = source.submit([9999, 0], None, |format, block| {
            match format {
                9999 => receiver.markers[0] = block,
                CF_DIB => receiver.image = block,
                _ => return Err(8),
            }
            Ok(())
        });
        assert_eq!(
            source.finish(result),
            Err(ClipboardError::AfterTransfer { cleanup })
        );
        assert!(source.markers[0].is_null() && source.image.is_null());
        drop(source);
        assert!(!receiver.markers[0].is_null() && !receiver.image.is_null());
        assert_eq!(receiver.cleanup(), None);
    }

    #[test]
    fn marker_and_image_rejection_preserve_ownership() {
        for reject in [9_999, 10_000, CF_DIB] {
            let mut session = Session {
                policy: Policy {
                    history: false,
                    cloud: true,
                },
                ..Default::default()
            };
            session.prepare(pixel()).unwrap();
            // This guard owns only the blocks that the simulated receiver accepted.
            let mut accepted = Session::default();
            let mut calls = Vec::new();
            let result = session.submit([9_999, 10_000], None, |id, block| {
                calls.push(id);
                if id == reject {
                    return Err(8);
                }
                match id {
                    9_999 => accepted.markers[0] = block,
                    10_000 => accepted.markers[1] = block,
                    CF_DIB => accepted.image = block,
                    _ => unreachable!(),
                }
                Ok(())
            });
            let stage = if reject == CF_DIB {
                Failure::SetImage(8)
            } else {
                Failure::SetMarker(8)
            };
            assert_eq!(result, Err(stage));
            let expected = [9_999, 10_000, CF_DIB];
            let failed = expected.iter().position(|&id| id == reject).unwrap();
            assert_eq!(calls, &expected[..=failed]);
            for index in 0..2 {
                assert_eq!(session.markers[index].is_null(), index < failed);
                assert_eq!(accepted.markers[index].is_null(), index >= failed);
            }
            assert!(!session.image.is_null());
            assert_eq!(
                session.finish(result),
                Err(ClipboardError::BeforeTransfer {
                    cause: stage,
                    cleanup: None,
                })
            );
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
