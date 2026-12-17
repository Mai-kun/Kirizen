//! Join settled views of the same vertically scrolling rectangle. Require a
//! unique downward displacement and exact RGB equality throughout the seam.
use kirizen::image::{ImageView, Layout, OwnedImage};

const EDGE: u32 = 16_384;
const BYTES: usize = 64 << 20;

struct Row<'a>(&'a [u8]);

impl PartialEq for Row<'_> {
    fn eq(&self, other: &Self) -> bool {
        // All rows have the same validated width. Ignore the reserved X byte.
        self.0 == other.0
            || self
                .0
                .as_chunks::<4>()
                .0
                .iter()
                .zip(other.0.as_chunks::<4>().0)
                .all(|(a, b)| a[..3] == b[..3])
    }
}

fn rows(view: ImageView<'_>) -> Result<Vec<Row<'_>>, ()> {
    let layout = view.layout();
    if view.has_alpha() || layout.width().max(layout.height()) > EDGE || layout.byte_len() > BYTES {
        return Err(());
    }
    let mut result = Vec::new();
    result
        .try_reserve_exact(layout.height() as usize)
        .map_err(|_| ())?;
    for row in view.bytes().chunks_exact(layout.stride()) {
        result.push(Row(&row[..layout.width() as usize * 4]));
    }
    Ok(result)
}

/// KMP over rows. Return the longest and next longest suffix of a matching
/// a prefix of b. Linear even for a screen full of repeated identical lines.
fn overlap(a: &[Row<'_>], b: &[Row<'_>]) -> Result<(usize, usize), ()> {
    let mut links = Vec::new();
    links.try_reserve_exact(b.len() + 1).map_err(|_| ())?;
    links.extend([0, 0]);
    let extend = |mut n: usize, row: &Row<'_>, links: &[usize]| {
        while n > 0 && b[n] != *row {
            n = links[n];
        }
        n + usize::from(b[n] == *row)
    };
    for i in 1..b.len() {
        links.push(extend(links[i], &b[i], &links));
    }
    // a and b are equally tall, so a complete match can only occur at the
    // final row. All link lookups above use proper prefixes.
    let mut n = 0;
    for row in a {
        n = extend(n, row, &links);
    }
    Ok((n, links[n]))
}

/// Return false on an unchanged viewport. Nothing changes on rejection.
/// A fixed header appears once at the top of the accumulated image. The
/// moving body and optional fixed footer end at the bottom of that image.
pub fn append(image: &mut OwnedImage, next: ImageView<'_>) -> Result<bool, ()> {
    let layout = image.view().layout();
    if layout.width() != next.layout().width() || layout.height() < next.layout().height() {
        return Err(());
    }
    let old = rows(image.view())?;
    let new = rows(next)?;
    let head = old.iter().zip(&new).take_while(|(a, b)| a == b).count();
    let tail = old
        .iter()
        .rev()
        .zip(new.iter().rev())
        .take_while(|(a, b)| a == b)
        .count();
    if head + tail >= new.len() {
        return Ok(false);
    }
    let incoming = &new[head..new.len() - tail];
    let previous = &old[old.len() - new.len() + head..old.len() - tail];
    let minimum = incoming.len().div_ceil(5).max(24);
    let (matched, alternative) = overlap(previous, incoming)?;
    if matched < minimum
        || matched == incoming.len()
        || alternative >= minimum
        || incoming[..matched]
            .windows(2)
            .filter(|pair| pair[0] != pair[1])
            .take(4)
            .count()
            < 4
        || overlap(incoming, previous)?.0 >= minimum
    {
        return Err(());
    }
    let advance = incoming.len() - matched;
    let height = layout.height().checked_add(advance as u32).ok_or(())?;
    let output = Layout::packed(layout.width(), height).map_err(|_| ())?;
    if height > EDGE || output.byte_len() > BYTES {
        return Err(());
    }

    // Construct the successor before replacing the old image. At most three
    // 64 MiB buffers overlap here. The caller releases its desktop first.
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(output.byte_len())
        .map_err(|_| ())?;
    pixels.extend_from_slice(&image.view().bytes()[..(old.len() - tail) * layout.stride()]);
    for row in &new[head + matched..] {
        pixels.extend_from_slice(row.0);
    }
    *image = OwnedImage::from_packed(layout.width(), height, pixels).map_err(|_| ())?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(w: u32, h: u32, top: u32, bars: u32) -> OwnedImage {
        let mut bytes = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            let id = if y < bars {
                65535
            } else if y >= h - bars {
                65534
            } else {
                y + top
            };
            for x in 0..w {
                bytes.extend_from_slice(&[id as u8, (id >> 8) as u8, x as u8, 0]);
            }
        }
        OwnedImage::from_packed(w, h, bytes).unwrap()
    }

    #[test]
    fn multiple_frames_fixed_edges_and_end() {
        for bars in [0, 12] {
            let mut first = frame(17, 180, 0, bars);
            for shift in [30, 110, 197] {
                let page = frame(17, 180, shift, bars);
                assert_eq!(append(&mut first, page.view()), Ok(true));
                assert_eq!(
                    first.view().bytes(),
                    frame(17, 180 + shift, 0, bars).view().bytes()
                );
                assert_eq!(append(&mut first, page.view()), Ok(false));
            }
        }
    }

    #[test]
    fn ignore_padding_and_reserved_channel() {
        let mut first = frame(5, 100, 0, 0);
        let mut bytes = Vec::new();
        for row in frame(5, 100, 21, 0).view().bytes().as_chunks::<20>().0 {
            for p in row.as_chunks::<4>().0 {
                bytes.extend_from_slice(&[p[0], p[1], p[2], 242]);
            }
            bytes.extend_from_slice(&[34, 35]);
        }
        let layout = Layout::new(5, 100, 22).unwrap();
        let incoming = ImageView::new(layout, &bytes).unwrap();
        assert_eq!(append(&mut first, incoming), Ok(true));
        assert_eq!(first.view().layout().height(), 121);
        assert_eq!(append(&mut first, incoming), Ok(false));
        assert!(append(&mut first, ImageView::bgra(layout, &bytes).unwrap()).is_err());
    }

    #[test]
    fn reject_unproven_seams_without_mutation() {
        let mut first = frame(6, 120, 0, 0);
        let mut animated = frame(6, 120, 30, 0);
        animated.pixels_mut()[6 * 4 * 45 + 2] ^= 1;
        for bad in [
            frame(7, 120, 20, 0),
            frame(6, 120, 120, 0),
            frame(6, 120, 105, 0),
            animated,
        ] {
            assert!(append(&mut first, bad.view()).is_err());
        }
        let mut later = frame(6, 120, 22, 0);
        assert!(append(&mut later, first.view()).is_err());
        assert_eq!(first.view().bytes(), frame(6, 120, 0, 0).view().bytes());
        let periodic = |offset| {
            let mut f = frame(6, 120, offset, 0);
            for p in f.pixels_mut().as_chunks_mut::<4>().0.iter_mut() {
                p[0] %= 9;
            }
            f
        };
        assert!(append(&mut periodic(0), periodic(2).view()).is_err());
        assert!(
            append(
                &mut frame(1, EDGE, 0, 0),
                frame(1, 120, EDGE - 90, 0).view()
            )
            .is_err()
        );
    }

    #[test]
    #[ignore = "lead-only synthetic stitch timing in release mode"]
    fn profile() {
        for trial in 0..6 {
            let mut first = frame(1920, 1080, 0, 40);
            let second = frame(1920, 1080, 360, 40);
            let start = std::time::Instant::now();
            assert_eq!(append(&mut first, second.view()), Ok(true));
            let nanos = start.elapsed().as_nanos();
            assert_eq!(
                first.view().bytes(),
                frame(1920, 1440, 0, 40).view().bytes()
            );
            println!(
                "stitch trial={trial} ns={nanos} peak_image_bytes={}",
                1920 * 4 * (1080 * 2 + 1440)
            );
        }
    }
}
