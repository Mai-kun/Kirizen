//! Explicit, synchronous local PNG import into BGRX8 or straight BGRA8.
//! Ignore color profiles and text, take the high byte of 16-bit samples and
//! clear the color of fully transparent pixels before editing.
use crate::image::{Layout, OwnedImage};
use png::{BitDepth, ColorType, DecodeOptions, Decoder, DecodingError};
#[cfg(windows)]
use std::os::windows::{
    fs::{MetadataExt, OpenOptionsExt},
    io::AsRawHandle,
};
use std::{
    fmt,
    fs::OpenOptions,
    io::{BufRead, BufReader, Seek},
    path::Path,
};
#[cfg(windows)]
use windows_sys::Win32::Storage::FileSystem::*;

const FILE_LIMIT: u64 = 96 << 20;
const SURFACE_LIMIT: usize = 64 << 20;
const EDGE: u32 = 16_384;

/// Keep untrusted paths and file content out of diagnostics.
#[derive(Debug, PartialEq, Eq)]
pub enum InputError {
    Inaccessible,
    Invalid,
    Animated,
    Limit,
    Allocation,
}

use InputError::*;

impl fmt::Display for InputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PNG import failed ({self:?})")
    }
}

impl std::error::Error for InputError {}

impl From<DecodingError> for InputError {
    fn from(error: DecodingError) -> Self {
        match error {
            DecodingError::LimitsExceeded => Limit,
            DecodingError::IoError(e) if e.kind() != std::io::ErrorKind::UnexpectedEof => {
                Inaccessible
            }
            _ => Invalid,
        }
    }
}

/// Only accept explicit absolute PNG paths on local drives. Refuse devices,
/// links and offline placeholders. Deny concurrent writers during decoding.
#[cfg(windows)]
pub fn open(path: &Path) -> Result<OwnedImage, InputError> {
    let _parents = crate::export::local::validate(path).map_err(|_| Inaccessible)?;
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path)
        .map_err(|_| Inaccessible)?;
    let meta = file.metadata().map_err(|_| Inaccessible)?;
    const REFUSE: u32 = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    // SAFETY: this live File owns the handle for the duration of the query.
    if !meta.is_file()
        || meta.file_attributes() & REFUSE != 0
        || unsafe { GetFileType(file.as_raw_handle()) } != FILE_TYPE_DISK
    {
        return Err(Inaccessible);
    }
    if meta.len() > FILE_LIMIT {
        return Err(Limit);
    }
    decode(BufReader::new(file))
}

/// Open a regular local PNG, without following a final symlink or blocking on a FIFO.
#[cfg(target_os = "linux")]
pub fn open(path: &Path) -> Result<OwnedImage, InputError> {
    use std::os::unix::fs::OpenOptionsExt;
    let parent = crate::export::local::validate(path).map_err(|_| Inaccessible)?;
    const NOFOLLOW_NONBLOCK: i32 = 0o400000 | 0o4000;
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(NOFOLLOW_NONBLOCK)
        .open(crate::export::local::child(&parent, path).map_err(|_| Inaccessible)?)
        .map_err(|_| Inaccessible)?;
    let meta = file.metadata().map_err(|_| Inaccessible)?;
    if !meta.is_file() {
        return Err(Inaccessible);
    }
    if meta.len() > FILE_LIMIT {
        return Err(Limit);
    }
    decode(BufReader::new(file))
}

fn decode(source: impl BufRead + Seek) -> Result<OwnedImage, InputError> {
    let mut options = DecodeOptions::default();
    options.set_ignore_checksums(false);
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    let mut decoder = Decoder::new_with_options(source, options);
    // The crate accounts for decoder buffers on a best-effort basis.
    decoder.set_limits(png::Limits { bytes: 8 << 20 });
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let header = decoder.read_header_info()?;
    let (width, height) = (header.width, header.height);
    if width > EDGE || height > EDGE {
        return Err(Limit);
    }
    let len = Layout::packed(width, height).map_err(|_| Limit)?.byte_len();
    if len > SURFACE_LIMIT {
        return Err(Limit);
    }
    let mut reader = decoder.read_info()?;
    if reader.info().animation_control.is_some() || reader.info().frame_control.is_some() {
        return Err(Animated);
    }
    let (color, depth) = reader.output_color_type();
    let channels = color.samples();
    if depth != BitDepth::Eight
        || color == ColorType::Indexed
        || reader.output_buffer_size() != Some(len / 4 * channels)
    {
        return Err(Invalid);
    }
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(len).map_err(|_| Allocation)?;
    pixels.resize(len, 0);
    let frame = reader.next_frame(&mut pixels)?;
    if (frame.width, frame.height) != (width, height)
        || frame.line_size != width as usize * channels
        || (frame.color_type, frame.bit_depth) != (color, depth)
    {
        return Err(Invalid);
    }
    reader.finish()?;

    // Expand from the back so each destination pixel can only overwrite
    // already-consumed samples. No second full-size conversion surface.
    let alpha = matches!(color, ColorType::GrayscaleAlpha | ColorType::Rgba);
    for i in (0..len / 4).rev() {
        let s = &pixels[i * channels..][..channels];
        let (r, g, b, a) = match *s {
            [v] => (v, v, v, 255),
            [v, a] => (v, v, v, a),
            [r, g, b] => (r, g, b, 255),
            [r, g, b, a] => (r, g, b, a),
            _ => return Err(Invalid),
        };
        let pixel = if a == 0 {
            [0; 4]
        } else {
            [b, g, r, if alpha { a } else { 0 }]
        };
        pixels[i * 4..][..4].copy_from_slice(&pixel);
    }
    if alpha {
        OwnedImage::from_bgra(width, height, pixels)
    } else {
        OwnedImage::from_packed(width, height, pixels)
    }
    .map_err(|_| Invalid)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    fn png(color: ColorType, width: u32, data: &[u8]) -> Vec<u8> {
        let mut bytes = vec![];
        let mut encoder = png::Encoder::new(&mut bytes, width, 1);
        encoder.set_color(color);
        encoder.set_depth(BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(data).unwrap();
        writer.finish().unwrap();
        bytes
    }

    #[test]
    fn packed_samples_and_straight_alpha() {
        for (color, pixels, expected) in [
            (
                ColorType::Rgb,
                &[1, 2, 3, 4, 5, 6][..],
                [3, 2, 1, 0, 6, 5, 4, 0],
            ),
            (ColorType::Grayscale, &[10, 5], [10, 10, 10, 0, 5, 5, 5, 0]),
            (
                ColorType::GrayscaleAlpha,
                &[0, 128, 80, 255],
                [0, 0, 0, 128, 80, 80, 80, 255],
            ),
            (
                ColorType::Rgba,
                &[82, 91, 67, 0, 255, 0, 0, 128],
                [0, 0, 0, 0, 0, 0, 255, 128],
            ),
        ] {
            let image = decode(Cursor::new(png(color, 2, pixels))).unwrap();
            assert_eq!(
                image.has_alpha(),
                matches!(color, ColorType::GrayscaleAlpha | ColorType::Rgba)
            );
            assert_eq!(image.view().bytes(), expected);
        }
    }

    #[test]
    fn requires_a_complete_frame_and_valid_end() {
        let mut bytes = png(ColorType::Rgb, 1, &[1, 2, 3]);
        assert!(decode(Cursor::new(&bytes)).is_ok());
        for end in [0, 8, 33, bytes.len() - 12, bytes.len() - 1] {
            assert!(decode(Cursor::new(&bytes[..end])).is_err());
        }
        *bytes.last_mut().unwrap() ^= 1;
        assert!(decode(Cursor::new(bytes)).is_err());
    }

    #[test]
    fn reject_dimensions_before_reading_any_image_data() {
        for (w, h) in [(EDGE + 1, 1), (2, EDGE + 1), (4096, 4097)] {
            let mut bytes = Vec::new();
            let writer = png::Encoder::new(&mut bytes, w, h).write_header().unwrap();
            drop(writer);
            assert!(matches!(decode(Cursor::new(bytes)), Err(Limit)));
        }
    }
}
