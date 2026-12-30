//! One size contract for the ready bar and the recorder.
pub fn size(rect: [i32; 4], limit: u32, gif: bool) -> Option<(u32, u32)> {
    let [x, y, r, b] = rect;
    let w = r.checked_sub(x).filter(|v| *v > 0)? as u32;
    let h = b.checked_sub(y).filter(|v| *v > 0)? as u32;
    if w > 8192 || h > 8192 || w * h > 8_847_360 {
        return None;
    }
    let factor = (if gif { 1280.0 } else { 4096.0_f64 } / w as f64)
        .min(limit as f64 / h as f64)
        .min(1.0);
    let align = if gif { 1 } else { 2 };
    let fit = |v: u32| ((v as f64 * factor).round() as u32) / align * align;
    let (w, h) = (fit(w), fit(h));
    if w < 16 || h < 16 || h > if gif { 720 } else { 2160 } {
        return None;
    }
    Some((w, h))
}

#[test]
fn scaled_recordings_still_need_at_least_sixteen_pixels() {
    assert_eq!(size([0, 0, 1920, 16], 720, true), None);
    assert_eq!(size([-1920, 0, 0, 1080], 720, true), Some((1280, 720)));
    assert_eq!(size([0, 0, 17, 17], 1080, false), Some((16, 16)));
}
