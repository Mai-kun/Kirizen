use super::*;
#[test]
fn crop_lifetime_and_editor_promotion() {
    let bounds = Area {
        x: 1,
        y: 0,
        w: 2,
        h: 1,
    };
    let mut synthetic = [1u8, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0];
    // SAFETY: complete local frame, no points when count is zero.
    let handle = unsafe { doc_crop(synthetic.as_ptr(), 3, 1, bounds, ptr::null(), 0) };
    assert!(!handle.is_null());
    // SAFETY: own this single handle, take it back exactly once.
    let mut doc = unsafe { Box::from_raw(handle) };
    synthetic.fill(0);
    assert!(matches!(*doc, Doc::Still(_)));
    assert_eq!(doc.view().bytes(), [4, 5, 6, 0, 7, 8, 9, 0]);
    assert_eq!(doc_enter(&mut doc), 0);
    assert_eq!(doc_dirty(&doc), 0);
    let points = [[0, 0], [1, 0]];
    // SAFETY: points initialized, only text uses coverage bytes.
    assert_eq!(
        unsafe {
            doc_draw(
                &mut doc,
                Tool::Line as i32,
                points.as_ptr(),
                2,
                0xff0000,
                1,
                255,
                0,
                ptr::null(),
                0,
                0,
            )
        },
        0
    );
    assert_eq!(&doc.view().bytes()[..3], &[0, 0, 255]);
    assert_eq!(doc_dirty(&doc), 1);
    assert_eq!(doc_action(&mut doc, 0, 0, 0), 0);
    assert_eq!(doc.view().bytes(), [4, 5, 6, 0, 7, 8, 9, 0]);
    assert_eq!(doc_dirty(&doc), 0);
    assert_eq!(doc_history(&doc), 2);
}

#[test]
fn rejects_bad_abi_shapes() {
    let data = [0u8; 16];
    for b in [
        Area {
            x: 0,
            y: 0,
            w: -1,
            h: 1,
        },
        Area {
            x: i32::MAX,
            y: 0,
            w: 2,
            h: 1,
        },
        Area {
            x: 2,
            y: 0,
            w: 2,
            h: 2,
        },
    ] {
        // SAFETY: a full 2x2 frame, invalid selections, no path.
        assert!(unsafe { doc_crop(data.as_ptr(), 2, 2, b, ptr::null(), 0) }.is_null());
    }
}
