//! Dedicated black-mask release. This action never accepts an alternate
//! output source. Source storage, previous copies and the live undo history
//! are deliberately outside the released PNG's security boundary.
use kirizen::image::{ImageView, Layout, OwnedImage, Rect};
#[cfg(windows)]
use kirizen::locale::{error, tr};

pub(crate) fn sanitized(src: ImageView<'_>, rect: Rect) -> Result<OwnedImage, ()> {
    let [l, t, r, b] = rect.bounds();
    let layout = src.layout();
    if r > layout.width() || b > layout.height() {
        return Err(());
    }
    let out = Layout::packed(layout.width(), layout.height()).map_err(|_| ())?;
    if out.byte_len() > 64 << 20 {
        return Err(());
    }
    let mut buffer = Vec::new();
    buffer.try_reserve_exact(out.byte_len()).map_err(|_| ())?;
    buffer.resize(out.byte_len(), 0u8);
    for (y, (row, input)) in buffer
        .chunks_exact_mut(out.stride())
        .zip(src.bytes().chunks_exact(layout.stride()))
        .enumerate()
    {
        for (x, (dst, p)) in row
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(input.as_chunks::<4>().0)
            .enumerate()
        {
            dst[3] = 255;
            if (t..b).contains(&(y as u32)) && (l..r).contains(&(x as u32)) {
                continue;
            }
            let a = if src.has_alpha() {
                u32::from(p[3])
            } else {
                255
            };
            for i in 0..3 {
                dst[i] = ((u32::from(p[i]) * a + 255 * (255 - a) + 127) / 255) as u8
            }
        }
    }
    OwnedImage::from_packed(out.width(), out.height(), buffer).map_err(|_| ())
}

#[cfg(windows)]
pub fn release(src: ImageView<'_>, rect: Rect, filtered: bool) -> Result<(), ()> {
    if filtered {
        error(tr((
            "Undo blur and pixelation before redacting. Filters may spread private pixels.",
            "Отмените размытие и мозаичность перед скрытием данных. Фильтры могут переносить пиксели.",
        )));
        return Ok(());
    }
    if !crate::session::confirm(tr((
        "Save a separate PNG with the selected area permanently black and transparency on white? Check the entire secret is covered. Your document, history and earlier copies remain unchanged.",
        "Сохранить отдельный PNG с необратимым чёрным блоком и прозрачностью на белом? Проверьте границы. Документ, история и прошлые копии не изменятся.",
    ))) {
        return Ok(());
    }
    let result = sanitized(src, rect)?;
    if let Err(message) = crate::session::save(result.view(), None, "redacted") {
        error(message)
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn twins() {
        check(None);
    }
    #[test]
    #[ignore = "requires synthetic profile directory"]
    fn profile() {
        let path = std::path::PathBuf::from(std::env::var_os("KIRIZEN_CODEC_FIXTURE").unwrap());
        check(Some(&path));
    }
    fn check(out: Option<&std::path::Path>) {
        let l = Layout::packed(5, 3).unwrap();
        let mask = Rect::new(1, 1, 5, 3).unwrap();
        let mut a = [255; 60];
        a[..4].copy_from_slice(&[200, 30, 9, 0]);
        let mut b = a;
        for start in [24, 44] {
            b[start..start + 16].fill(11);
        }
        let sample = |data: &[u8]| sanitized(ImageView::bgra(l, data).unwrap(), mask).unwrap();
        let x = sample(&a);
        let y = sample(&b);
        if let Some(dir) = out {
            kirizen::export::save_png(x.view(), &dir.join("black1.png")).unwrap();
            kirizen::export::save_png(y.view(), &dir.join("black2.png")).unwrap();
        }
        assert_eq!(x.view().bytes(), y.view().bytes());
        assert_eq!(&x.view().bytes()[..4], &[255; 4]);
        assert_eq!(&x.view().bytes()[56..], &[0, 0, 0, 255]);
        assert!(sanitized(x.view(), Rect::new(0, 0, 6, 3).unwrap()).is_err());
    }
}
