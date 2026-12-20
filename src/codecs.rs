//! Additional formats for an explicit editor export. No clipboard or history side effects.
#[cfg(windows)]
use crate::session;
#[cfg(all(test, target_os = "linux"))]
use kirizen::export;
use kirizen::image::ImageView;
#[cfg(windows)]
use kirizen::{
    export::{self, ExportError},
    locale::{key, tr},
};
use std::io::{self, Write};

const LIMIT: usize = 64 << 20;

// Bound encoded output even for incompressible data. Internal allocations
// made by the encoders themselves are outside the writer's control.
#[derive(Default)]
struct Buffer(Vec<u8>);

impl Write for Buffer {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if data.len() > LIMIT - self.0.len() {
            return Err(io::Error::other("encoded image limit"));
        }
        self.0.try_reserve(data.len()).map_err(io::Error::other)?;
        self.0.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn web_samples(image: ImageView<'_>) -> Result<Vec<u8>, ()> {
    let l = image.layout();
    let alpha = image.has_alpha();
    let mut samples = Vec::new();
    let w = l.width() as usize;
    samples
        .try_reserve_exact(w * l.height() as usize * if alpha { 4 } else { 3 })
        .map_err(|_| ())?;
    for row in image.bytes().chunks_exact(l.stride()) {
        for p in row[..4 * w].as_chunks::<4>().0 {
            if alpha && p[3] == 0 {
                samples.extend_from_slice(&[0; 4]);
            } else {
                samples.extend_from_slice(&[p[2], p[1], p[0]]);
                if alpha {
                    samples.push(p[3])
                }
            }
        }
    }
    Ok(samples)
}

pub(crate) fn encode(image: ImageView<'_>, ext: &str, quality: u8) -> Result<Vec<u8>, ()> {
    let layout = image.layout();
    let (w, h) = (layout.width(), layout.height());
    if w.max(h) > 16384 || layout.byte_len() > LIMIT {
        return Err(());
    }
    let mut buf = Buffer::default();
    match ext {
        "jpg" if (1..=100).contains(&quality) => {
            // Bgra in jpeg-encoder ignores the fourth channel. Reuse an opaque
            // packed image directly. Only matte or padded inputs need a copy.
            let packed;
            let input = if image.has_alpha() || layout.stride() != w as usize * 4 {
                packed = image.on_white().map_err(|_| ())?;
                packed.view()
            } else {
                image
            };
            let mut encoder = jpeg_encoder::Encoder::new(&mut buf, quality);
            encoder.set_sampling_factor(jpeg_encoder::SamplingFactor::F_1_1);
            encoder
                .encode(
                    input.bytes(),
                    w as u16,
                    h as u16,
                    jpeg_encoder::ColorType::Bgra,
                )
                .map_err(|_| ())?;
        }
        // The WebP encoder stages its own VP8L frame in addition to the
        // converted channels and destination. Halve the input cap here.
        "webp" if layout.byte_len() <= LIMIT / 2 => {
            let samples = web_samples(image)?;
            let color = if image.has_alpha() {
                image_webp::ColorType::Rgba8
            } else {
                image_webp::ColorType::Rgb8
            };
            image_webp::WebPEncoder::new(&mut buf)
                .encode(&samples, w, h, color)
                .map_err(|_| ())?;
        }
        _ => return Err(()),
    }
    Ok(buf.0)
}

#[cfg(windows)]
pub fn save(image: ImageView<'_>, ext: &str, quality: u8) -> Result<bool, &'static str> {
    if ext == "jpg"
        && image.has_alpha()
        && !session::confirm(tr((
            "JPEG removes transparency. Export on a white background?",
            "JPEG не сохраняет прозрачность. Экспортировать на белом фоне?",
        )))
    {
        return Ok(false);
    }
    let mut encoded = None;
    loop {
        let Some(path) =
            session::file_dialog(false, ext).map_err(|_| tr(key::COULD_NOT_OPEN_OR_COMPLETE))?
        else {
            return Ok(false);
        };
        if encoded.is_none() {
            encoded = Some(encode(image, ext, quality).map_err(|_| {
                tr((
                    "Cannot encode this image. Try a smaller crop or PNG.",
                    "Не удалось закодировать изображение. Уменьшите область или выберите PNG.",
                ))
            })?);
        }
        let suffix = if ext == "jpg"
            && path
                .extension()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.eq_ignore_ascii_case("jpeg"))
        {
            "jpeg"
        } else {
            ext
        };
        match export::save_encoded(encoded.as_deref().unwrap_or_default(), &path, suffix) {
            Ok(()) => return Ok(true),
            Err(ExportError::AlreadyExists) => {
                kirizen::locale::error(tr(key::FILE_ALREADY_EXISTS_CHOOSE_A))
            }
            Err(ExportError::Cleanup { .. }) => return Err(tr(key::SAVE_FAILED_A_TEMPORARY_IMAGE)),
            Err(_) => {
                return Err(tr((
                    "Export failed. Check the file extension, local destination and free space.",
                    "Ошибка экспорта. Проверьте расширение файла, локальную папку и свободное место.",
                )));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kirizen::image::Layout;

    #[test]
    fn channels_padding_and_limits() {
        let layout = Layout::new(1, 2, 5).unwrap();
        let bytes = [1, 2, 3, 0, 9, 5, 6, 7, 128, 9];
        let alpha = ImageView::bgra(layout, &bytes).unwrap();
        let opaque = ImageView::new(layout, &bytes).unwrap();
        assert_eq!(web_samples(alpha).unwrap(), [0, 0, 0, 0, 7, 6, 5, 128]);
        assert_eq!(web_samples(opaque).unwrap(), [3, 2, 1, 7, 6, 5]);
        assert_eq!(
            encode(alpha, "jpg", 90).unwrap(),
            encode(alpha.on_white().unwrap().view(), "jpg", 90).unwrap()
        );
        assert!(encode(opaque, "jpg", 0).is_err());
        assert!(encode(opaque, "jpg", 101).is_err());
        assert!(encode(opaque, "jpeg2000", 90).is_err());
        let oversized = Layout::packed(16385, 1).unwrap();
        let data = vec![0; oversized.byte_len()];
        assert!(encode(ImageView::new(oversized, &data).unwrap(), "webp", 90).is_err());
        let single = ImageView::bgra(Layout::packed(1, 1).unwrap(), &[5, 6, 7, 128]).unwrap();
        assert_eq!(&encode(single, "webp", 90).unwrap()[12..16], b"VP8L");
    }

    #[test]
    #[ignore = "requires an explicit, fresh KIRIZEN_CODEC_FIXTURE directory for synthetic output"]
    fn profile() {
        use std::{env, fs, path::PathBuf, time::Instant};
        let root = PathBuf::from(env::var_os("KIRIZEN_CODEC_FIXTURE").unwrap());
        assert!(root.is_absolute());
        fs::create_dir(&root).unwrap();
        let layout = Layout::packed(1920, 1080).unwrap();
        let mut pixels = Vec::with_capacity(layout.byte_len());
        for y in 0..1080 {
            for x in 0..1920 {
                pixels.extend_from_slice(&[
                    (255 * (x + y) / 2998) as u8,
                    (255 * y / 1079) as u8,
                    (255 * x / 1919) as u8,
                    ((x % 4) * 85) as u8,
                ]);
            }
        }
        for trial in 0..3 {
            for (file, ext, quality) in [
                ("gradient.png", "png", 0),
                ("q60.jpg", "jpg", 60),
                ("q90.jpg", "jpg", 90),
                ("gradient.webp", "webp", 0),
                ("alpha.webp", "webp", 0),
            ] {
                let image = if file == "alpha.webp" {
                    ImageView::bgra(layout, &pixels)
                } else {
                    ImageView::new(layout, &pixels)
                }
                .unwrap();
                let path = root.join(if trial == 0 {
                    file.to_owned()
                } else {
                    format!("{trial}-{file}")
                });
                let start = Instant::now();
                if ext == "png" {
                    export::save_png(image, &path).unwrap()
                } else {
                    let data = encode(image, ext, quality).unwrap();
                    export::save_encoded(&data, &path, ext).unwrap();
                }
                let elapsed = start.elapsed().as_micros();
                println!(
                    "export file={file} trial={trial} us={elapsed} bytes={}",
                    path.metadata().unwrap().len()
                );
                if trial != 0 {
                    fs::remove_file(path).unwrap()
                }
            }
        }
    }
}
