//! Explicit lossless RGB8 or straight RGBA8 output. PNG streams one row
//! at a time. Encoded JPEG and WebP use the same local publication rules.

use crate::image::{ImageView, Layout, MAX_LIVE_BYTES};
use png::{DeflateCompression as Compression, EncodingError};
use std::{
    fmt,
    io::{self, Write},
    path::Path,
};

/// No export error signifies successful publication. Cleanup failure means a
/// private staging file may remain. The borrowed image remains usable.
#[derive(Debug)]
#[non_exhaustive]
pub enum ExportError {
    InvalidPath,
    BudgetExceeded,
    Allocation,
    Create(io::Error),
    Encode(EncodingError),
    Write(io::Error),
    AlreadyExists,
    Publish(io::Error),
    #[cfg(target_os = "linux")]
    PublishedCleanup(io::Error),
    Cleanup {
        original: Box<Self>,
        cleanup: io::Error,
    },
}

use ExportError as Error;

impl fmt::Display for ExportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Image export failed ({self:?})")
    }
}

impl std::error::Error for ExportError {}

/// Save to an explicit absolute drive-local .png path in an existing trusted
/// directory. A destination that already exists is never replaced. Reparse
/// directories and device paths are unsupported. Staging inherits directory
/// permissions. A crash can leave a temporary file. No durability guarantee.
///
/// Synchronous. Cancel before invoking. Close the frozen source first when
/// only the independent crop is needed.
pub fn save_png(image: ImageView<'_>, destination: &Path) -> Result<(), ExportError> {
    save(image, destination, Compression::Level(1)).map(|_| ())
}

/// Publish a completed, in-memory encoder result. The caller is responsible
/// for codec validity and accounting for any concurrently retained images.
/// The extension must match the chosen encoder and actual destination.
pub fn save_encoded(bytes: &[u8], destination: &Path, extension: &str) -> Result<(), ExportError> {
    if bytes.is_empty() || bytes.len() > MAX_LIVE_BYTES {
        return Err(Error::BudgetExceeded);
    }
    if !matches!(extension, "jpg" | "jpeg" | "webp") {
        return Err(Error::InvalidPath);
    }
    let _directory = local::validate_extension(destination, extension)?;
    let mut stage = local::Stage::create(destination)?;
    stage
        .file()
        .write_all(bytes)
        .and_then(|_| stage.file().flush())
        .map_err(Error::Write)
        .and_then(|_| stage.publish(destination))
        .map_err(|err| stage.abort(err))
}

/// Nanoseconds spent converting, encoding, writing/publishing and releasing.
#[cfg(feature = "timing")]
pub fn save_png_timed(
    image: ImageView<'_>,
    destination: &Path,
    mode: Compression,
) -> Result<[u64; 4], ExportError> {
    save(image, destination, mode)
}

// Keep the measurement path identical except for the clocks.
struct Timer(#[cfg(feature = "timing")] std::time::Instant);

impl Timer {
    fn start() -> Self {
        Self(
            #[cfg(feature = "timing")]
            std::time::Instant::now(),
        )
    }

    fn ns(self) -> u64 {
        #[cfg(feature = "timing")]
        return self.0.elapsed().as_nanos() as u64;
        #[cfg(not(feature = "timing"))]
        0
    }
}

fn row_size(layout: Layout, alpha: bool) -> Result<usize, Error> {
    // One conversion row plus png 0.18.1's previous, current and filtered
    // rows. Reserve a further 2 MiB for compression, chunks and buffered I/O.
    // This allowance is a planning bound, not a limit on the allocator.
    let rgb = (layout.width() as usize)
        .checked_mul(if alpha { 4 } else { 3 })
        .ok_or(Error::BudgetExceeded)?;
    let live = rgb
        .checked_mul(4)
        .and_then(|n| n.checked_add(layout.byte_len()))
        .and_then(|n| n.checked_add(2 * 1024 * 1024))
        .ok_or(Error::BudgetExceeded)?;
    if live > MAX_LIVE_BYTES {
        return Err(Error::BudgetExceeded);
    }
    Ok(rgb)
}

// png may write its last partial IDAT chunk during Drop. Remember even an I/O
// error swallowed there, so a failed chunk can never be published as success.
struct Sink<W> {
    writer: W,
    error: Option<io::Error>,
    nanos: u64,
}

impl<W: Write> Sink<W> {
    fn record(&mut self, action: impl FnOnce(&mut W) -> io::Result<()>) -> io::Result<()> {
        if let Some(err) = &self.error {
            return Err(err.kind().into());
        }
        let timer = Timer::start();
        let result = action(&mut self.writer);
        self.nanos += timer.ns();
        result.map_err(|err| {
            let kind = err.kind();
            self.error = Some(err);
            io::Error::from(kind)
        })
    }
}

impl<W: Write> Write for Sink<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.record(|w| w.write_all(bytes))?;
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        self.record(Write::flush)
    }
}

fn encode(
    image: ImageView<'_>,
    output: impl Write,
    rgb: &mut [u8],
    compression: Compression,
) -> Result<[u64; 3], Error> {
    let timer = Timer::start();
    let layout = image.layout();
    let mut sink = Sink {
        writer: output,
        error: None,
        nanos: 0,
    };
    let mut conversion = 0;
    let result = (|| {
        let mut encoder = png::Encoder::new(&mut sink, layout.width(), layout.height());
        encoder.set_color(if image.has_alpha() {
            png::ColorType::Rgba
        } else {
            png::ColorType::Rgb
        });
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_filter(png::Filter::Adaptive);
        encoder.set_deflate_compression(compression);
        let mut writer = encoder.write_header()?;
        let mut stream = writer.stream_writer_with_size(64 * 1024)?;
        for row in image.bytes().chunks_exact(layout.stride()) {
            let start = Timer::start();
            // The output row length bounds zip, excluding padding even when
            // the extra bytes form complete groups of four.
            if image.has_alpha() {
                for (dst, src) in rgb
                    .as_chunks_mut::<4>()
                    .0
                    .iter_mut()
                    .zip(row.as_chunks::<4>().0)
                {
                    *dst = if src[3] == 0 {
                        [0; 4]
                    } else {
                        [src[2], src[1], src[0], src[3]]
                    };
                }
            } else {
                for (dst, src) in rgb
                    .as_chunks_mut::<3>()
                    .0
                    .iter_mut()
                    .zip(row.as_chunks::<4>().0)
                {
                    *dst = [src[2], src[1], src[0]];
                }
            }
            conversion += start.ns();
            stream.write_all(rgb)?;
        }
        stream.finish()?;
        writer.finish()
    })();
    if let Some(error) = sink.error {
        return Err(Error::Write(error));
    }
    result.map_err(Error::Encode)?;
    Ok([conversion, timer.ns() - conversion - sink.nanos, sink.nanos])
}

/// Encode before opening the clipboard. Allow for both copies during the
/// transfer into movable global memory, then release the Vec before the DIB.
#[cfg(windows)]
pub(crate) fn clipboard_png(
    image: ImageView<'_>,
    dib_and_markers: usize,
) -> Result<Vec<u8>, Error> {
    struct Bounded {
        bytes: Vec<u8>,
        limit: usize,
    }

    impl Write for Bounded {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if data.len() > self.limit - self.bytes.len() {
                return Err(io::ErrorKind::FileTooLarge.into());
            }
            let needed = self.bytes.len() + data.len();
            if needed > self.bytes.capacity() {
                let target = needed.max(self.bytes.capacity() * 2).min(self.limit);
                self.bytes
                    .try_reserve_exact(target - self.bytes.len())
                    .map_err(|_| io::ErrorKind::OutOfMemory)?;
            }
            self.bytes.extend_from_slice(data);
            Ok(data.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let size = row_size(image.layout(), image.has_alpha())?;
    let available = MAX_LIVE_BYTES - image.layout().byte_len();
    let scratch = 4 * size + 2 * 1024 * 1024;
    let limit = available
        .checked_sub(dib_and_markers.max(scratch))
        .ok_or(Error::BudgetExceeded)?
        .min(available / 2);
    let mut buffer = Bounded {
        bytes: Vec::new(),
        limit,
    };
    let mut row = Vec::new();
    row.try_reserve_exact(size).map_err(|_| Error::Allocation)?;
    row.resize(size, 0);
    match encode(image, &mut buffer, &mut row, Compression::Level(1)) {
        Ok(_) => Ok(buffer.bytes),
        Err(Error::Write(e)) if e.kind() == io::ErrorKind::FileTooLarge => {
            Err(Error::BudgetExceeded)
        }
        Err(Error::Write(e)) if e.kind() == io::ErrorKind::OutOfMemory => Err(Error::Allocation),
        Err(e) => Err(e),
    }
}

fn save(
    image: ImageView<'_>,
    destination: &Path,
    compression: Compression,
) -> Result<[u64; 4], Error> {
    let size = row_size(image.layout(), image.has_alpha())?;
    let mut rgb = Vec::new();
    rgb.try_reserve_exact(size).map_err(|_| Error::Allocation)?;
    rgb.resize(size, 0);
    let start = Timer::start();
    let directory = local::validate(destination)?;
    let mut stage = local::Stage::create(destination)?;
    let setup = start.ns();
    let result = encode(
        image,
        io::BufWriter::with_capacity(64 * 1024, stage.file()),
        &mut rgb,
        compression,
    );
    let finish = Timer::start();
    let result = result.and_then(|times| {
        stage.publish(destination)?;
        Ok(times)
    });
    let publication = finish.ns();
    let closing = Timer::start();
    let result = result.map_err(|err| stage.abort(err));
    drop(stage);
    drop(directory);
    drop(rgb);
    result.map(|[convert, encode, writes]| {
        [convert, encode, setup + writes + publication, closing.ns()]
    })
}

/// Create a child of a checked local Pictures folder. Normal publication
/// validates and pins the destination again, including this new component.
#[cfg(windows)]
pub fn pictures_directory(pictures: &Path) -> Result<std::path::PathBuf, ExportError> {
    let root = pictures.join("Kirizen");
    let _pins = local::pin_parent(&root)?;
    match std::fs::create_dir(&root) {
        Ok(()) => Ok(root),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(root),
        Err(e) => Err(ExportError::Create(e)),
    }
}

/// Hold every local directory against rename and reject reparse points.
#[cfg(windows)]
pub fn pin_local_parent(path: &Path) -> Result<Vec<std::fs::File>, ExportError> {
    local::pin_parent(path)
}

/// Pin a trusted existing parent chain during local recording publication.
#[cfg(windows)]
pub fn recording_directory(path: &Path, gif: bool) -> Result<Vec<std::fs::File>, ExportError> {
    local::validate_extension(path, if gif { "gif" } else { "mp4" })
}

/// Complete a recording made in a trusted, pinned private folder. The exclusive
/// file handle must have DELETE access and refer to the finalized stage.
/// The caller keeps any incomplete file for recovery if publication fails.
#[cfg(windows)]
pub fn publish_recording(file: std::fs::File, destination: &Path) -> Result<(), ExportError> {
    let gif = destination
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("gif"));
    let _directory = recording_directory(destination, gif)?;
    local::publish_recording(file, destination)
}

#[cfg(target_os = "linux")]
#[path = "../linux/output.rs"]
pub(crate) mod local;

#[cfg(windows)]
pub(crate) mod local {
    use super::*;
    use std::{
        fs::{File, OpenOptions},
        mem::offset_of,
        os::windows::{
            ffi::OsStrExt,
            fs::{MetadataExt, OpenOptionsExt},
            io::AsRawHandle,
        },
        sync::atomic::{AtomicU64, Ordering},
    };
    use windows_sys::Win32::{Foundation::GENERIC_WRITE, Storage::FileSystem::*};

    fn ordinary(part: &str) -> bool {
        if part.is_empty()
            || part.ends_with([' ', '.'])
            || part.contains([':', '*', '?', '"', '<', '>', '|'])
            || part.chars().any(|c| c < ' ')
        {
            return false;
        }
        let stem = part
            .split('.')
            .next()
            .unwrap_or("")
            .trim_end_matches(' ')
            .to_ascii_uppercase();
        !matches!(
            stem.as_str(),
            "CON" | "NUL" | "AUX" | "PRN" | "CONIN$" | "CONOUT$"
        ) && !matches!(
            stem.strip_prefix("COM")
                .or_else(|| stem.strip_prefix("LPT")),
            Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
        )
    }

    pub(crate) fn validate(path: &Path) -> Result<Vec<File>, Error> {
        validate_extension(path, "png")
    }

    pub(super) fn validate_extension(path: &Path, extension: &str) -> Result<Vec<File>, Error> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
        {
            return Err(Error::InvalidPath);
        }
        pin_parent(path)
    }

    pub(super) fn pin_parent(path: &Path) -> Result<Vec<File>, Error> {
        let s = path.to_str().ok_or(Error::InvalidPath)?;
        if !path.is_absolute()
            || s.len() > 32767
            || !s.as_bytes()[0].is_ascii_alphabetic()
            || !s[3..].split(['\\', '/']).all(ordinary)
        {
            return Err(Error::InvalidPath);
        }
        let root = [u16::from(s.as_bytes()[0]), 58, 92, 0];
        // SAFETY: NUL-terminated drive root, borrowed only during this call.
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) {
            return Err(Error::InvalidPath); // accept removable, fixed and RAM disk
        }
        // Hold each directory without delete sharing until rename/cleanup.
        // Open the component itself, never follow a junction to another path.
        let parent = path.parent().ok_or(Error::InvalidPath)?;
        let mut pins = Vec::new();
        let mut current = std::path::PathBuf::new();
        for part in parent.components() {
            current.push(part);
            if !current.is_absolute() {
                continue;
            }
            let pin = OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&current)
                .map_err(Error::Create)?;
            let meta = pin.metadata().map_err(Error::Create)?;
            if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                return Err(Error::InvalidPath);
            }
            pins.push(pin);
        }
        Ok(pins)
    }

    pub(crate) fn publish_recording(file: File, destination: &Path) -> Result<(), Error> {
        Stage {
            file,
            pending: false,
        }
        .publish(destination)
    }
    pub(super) struct Stage {
        file: File,
        pending: bool,
    }

    impl Stage {
        pub(super) fn create(destination: &Path) -> Result<Self, Error> {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            for _ in 0..16 {
                let id = NEXT.fetch_add(1, Ordering::Relaxed);
                let temp =
                    destination.with_file_name(format!(".kirizen-{}-{id}.tmp", std::process::id()));
                match OpenOptions::new()
                    .access_mode(GENERIC_WRITE | DELETE)
                    .write(true)
                    .create_new(true)
                    .share_mode(0)
                    .open(temp)
                {
                    Ok(file) => {
                        return Ok(Self {
                            file,
                            pending: true,
                        });
                    }
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                    Err(e) => return Err(Error::Create(e)),
                }
            }
            Err(Error::Create(io::ErrorKind::AlreadyExists.into()))
        }

        pub(super) fn file(&mut self) -> &mut File {
            &mut self.file
        }

        pub(super) fn publish(&mut self, destination: &Path) -> Result<(), Error> {
            let name = destination.as_os_str().encode_wide();
            let bytes = name.clone().count() * 2;
            // The validated path is at most 32767 UTF-8 bytes. Its UTF-16
            // count is no larger. Allocate a zeroed, pointer-aligned packet
            // with trailing NUL. The zero flags field disables replacement.
            let size = size_of::<FILE_RENAME_INFO>() + bytes;
            let mut packet = vec![0usize; size.div_ceil(size_of::<usize>())];
            let data = packet.as_mut_ptr().cast::<u8>();
            // SAFETY: This writable allocation covers the full C header and
            // flexible UTF-16 tail. All fields are naturally aligned. No API
            // retains the pointers. The live file has DELETE access and the
            // rename targets exactly this handle, never a reopened pathname.
            let renamed = unsafe {
                (*data.cast::<FILE_RENAME_INFO>()).FileNameLength = bytes as u32;
                let tail = data
                    .add(offset_of!(FILE_RENAME_INFO, FileName))
                    .cast::<u16>();
                for (i, ch) in name.enumerate() {
                    tail.add(i).write(ch);
                }
                SetFileInformationByHandle(
                    self.file.as_raw_handle(),
                    FileRenameInfo,
                    data.cast(),
                    size as u32,
                )
            };
            if renamed == 0 {
                let e = io::Error::last_os_error();
                return Err(if e.kind() == io::ErrorKind::AlreadyExists {
                    Error::AlreadyExists
                } else {
                    Error::Publish(e)
                });
            }
            self.pending = false;
            Ok(())
        }

        fn remove(&mut self) -> io::Result<()> {
            if self.pending {
                let info = FILE_DISPOSITION_INFO { DeleteFile: true };
                // SAFETY: This live, exclusively owned DELETE-capable handle
                // still references our staging file. The input is borrowed
                // for this synchronous call. File::drop closes the handle.
                let ok = unsafe {
                    SetFileInformationByHandle(
                        self.file.as_raw_handle(),
                        FileDispositionInfo,
                        std::ptr::from_ref(&info).cast(),
                        size_of_val(&info) as u32,
                    )
                };
                if ok == 0 {
                    return Err(io::Error::last_os_error());
                }
                self.pending = false;
            }
            Ok(())
        }

        pub(super) fn abort(&mut self, original: Error) -> Error {
            match self.remove() {
                Ok(()) => original,
                Err(cleanup) => Error::Cleanup {
                    original: Box::new(original),
                    cleanup,
                },
            }
        }
    }
    impl Drop for Stage {
        fn drop(&mut self) {
            let _ = self.remove();
        }
    }

    #[test]
    fn cleanup_preserves_both_errors_without_delete_access() {
        let path = std::env::temp_dir().join(format!("kirizen-cleanup-{}.tmp", std::process::id()));
        // A test-owned handle without DELETE access exercises a real OS rejection.
        let mut stage = Stage {
            file: File::create_new(&path).unwrap(),
            pending: true,
        };
        let err = stage.abort(Error::AlreadyExists);
        drop(stage);
        std::fs::remove_file(&path).unwrap();
        let Error::Cleanup { original, cleanup } = err else {
            panic!("expected cleanup failure")
        };
        assert!(matches!(*original, Error::AlreadyExists));
        assert_eq!(cleanup.kind(), io::ErrorKind::PermissionDenied);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn includes_padding_and_encoder_rows_in_budget() {
        let limit = MAX_LIVE_BYTES - 2 * 1024 * 1024 - 12;
        assert_eq!(
            row_size(Layout::new(1, 1, limit).unwrap(), false).unwrap(),
            3
        );
        assert!(matches!(
            row_size(Layout::new(1, 1, limit).unwrap(), true),
            Err(Error::BudgetExceeded)
        ));
        assert!(matches!(
            row_size(Layout::new(1, 1, limit + 1).unwrap(), false),
            Err(Error::BudgetExceeded)
        ));
        assert!(matches!(
            row_size(Layout::packed(20_000_000, 1).unwrap(), false),
            Err(Error::BudgetExceeded)
        ));
    }

    #[test]
    fn straight_alpha_excludes_hidden_color_and_padding() {
        let pixels = [
            3, 5, 7, 9, 8, 8, 8, 0, 100, 103, 1, 2, 3, 255, 4, 5, 6, 127, 44, 44,
        ];
        let view = ImageView::bgra(Layout::new(2, 2, 10).unwrap(), &pixels).unwrap();
        let mut bytes = Vec::new();
        encode(view, &mut bytes, &mut [0; 8], Compression::Level(1)).unwrap();
        let mut reader = png::Decoder::new(io::Cursor::new(bytes))
            .read_info()
            .unwrap();
        let mut output = [0; 16];
        let info = reader.next_frame(&mut output).unwrap();
        assert_eq!(info.color_type, png::ColorType::Rgba);
        assert_eq!(output, [7, 5, 3, 9, 0, 0, 0, 0, 3, 2, 1, 255, 6, 5, 4, 127]);
        reader.finish().unwrap();
    }

    #[test]
    fn extension_must_match_known_encoder() {
        for (path, ext) in [
            (r"C:\file.jpg", "webp"),
            (r"C:\file.exe", "exe"),
            (r"C:\file.png", "png"),
        ] {
            assert!(matches!(
                save_encoded(&[1], Path::new(path), ext),
                Err(Error::InvalidPath)
            ));
        }
    }

    struct Partial {
        bytes: Vec<u8>,
        fail_once: bool,
    }

    impl Write for Partial {
        fn write(&mut self, data: &[u8]) -> io::Result<usize> {
            if self.fail_once && self.bytes.ends_with(b"IDAT") {
                self.fail_once = false;
                return Err(io::Error::from(io::ErrorKind::StorageFull));
            }
            let count = data.len().min(2);
            self.bytes.extend_from_slice(&data[..count]);
            Ok(count)
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn handles_short_writes_and_never_ignores_last_idat_failure() {
        let image = ImageView::new(Layout::packed(1, 1).unwrap(), &[1, 2, 3, 44]).unwrap();
        for mode in [
            Compression::FdeflateUltraFast,
            Compression::Level(1),
            Compression::Level(6),
        ] {
            let mut out = Partial {
                bytes: Vec::new(),
                fail_once: true,
            };
            let err = encode(image, &mut out, &mut [0; 3], mode).unwrap_err();
            assert!(!out.fail_once);
            assert!(matches!(err, Error::Write(e) if e.kind()==io::ErrorKind::StorageFull));
            out.bytes.clear();
            encode(image, &mut out, &mut [0; 3], mode).unwrap();
            assert!(out.bytes.ends_with(b"IEND\xaeB\x60\x82"));
        }
    }

    #[test]
    fn incomplete_encoder_input_fails_at_finish() {
        // Deliberately undersized scratch row at the private codec boundary.
        let image = ImageView::new(Layout::packed(2, 1).unwrap(), &[0; 8]).unwrap();
        assert!(matches!(
            encode(image, io::sink(), &mut [0; 3], Compression::Level(1)),
            Err(Error::Encode(_))
        ));
    }
}
