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
    let handle = unsafe {
        doc_crop(
            synthetic.as_ptr(),
            synthetic.len(),
            3,
            1,
            bounds,
            ptr::null(),
            0,
        )
    };
    assert!(!handle.is_null());
    // SAFETY: own this single handle, take it back exactly once.
    let mut doc = unsafe { Box::from_raw(handle) };
    synthetic.fill(0);
    assert!(matches!(*doc, Doc::Still(_)));
    assert_eq!(doc.view().bytes(), [4, 5, 6, 0, 7, 8, 9, 0]);
    assert_eq!(doc_enter(Some(&mut doc)), 0);
    assert_eq!(doc_dirty(Some(&doc)), 0);
    let points = [[0, 0], [1, 0]];
    // SAFETY: points initialized, only text uses coverage bytes.
    assert_eq!(
        unsafe {
            doc_draw(
                Some(&mut doc),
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
    assert_eq!(doc_dirty(Some(&doc)), 1);
    assert_eq!(doc_action(Some(&mut doc), 0, 0, 0), 0);
    assert_eq!(doc.view().bytes(), [4, 5, 6, 0, 7, 8, 9, 0]);
    assert_eq!(doc_dirty(Some(&doc)), 0);
    assert_eq!(doc_history(Some(&doc)), 2);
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
        assert!(unsafe { doc_crop(data.as_ptr(), data.len(), 2, 2, b, ptr::null(), 0) }.is_null());
    }
}

#[test]
fn mismatched_frame_storage_cannot_change_document() {
    let data = [1u8; 17];
    let bounds = || Area {
        x: 0,
        y: 0,
        w: 2,
        h: 2,
    };
    // SAFETY: all declared byte spans fit the local buffer. No lasso.
    unsafe {
        let handle = doc_crop(data.as_ptr(), 16, 2, 2, bounds(), ptr::null(), 0);
        assert!(!handle.is_null());
        let mut doc = Box::from_raw(handle);
        for len in [0, 15, 17] {
            assert!(doc_crop(data.as_ptr(), len, 2, 2, bounds(), ptr::null(), 0).is_null());
            assert_eq!(
                doc_append(Some(&mut doc), data.as_ptr(), len, 2, 2, bounds()),
                -1
            );
        }
        assert_eq!(doc.view().bytes(), &data[..16]);
        assert_eq!(doc_enter(Some(&mut doc)), 0);
        assert_eq!(doc_action(Some(&mut doc), 3, 1, 4), 0);
        // Reacquire after mutation even when byte count is unchanged.
        let view = doc_view(Some(&doc));
        assert_eq!((view.w, view.h), (1, 4));
        assert_eq!(view.pixels, doc.view().bytes().as_ptr());
        assert_eq!(doc_save(Some(&mut doc), ptr::null(), 90, 1), -1);
        assert_eq!(
            doc_save(Some(&mut doc), c"invalid.jpg".as_ptr(), 346, 1),
            -1
        );
        assert_eq!(doc_dirty(Some(&doc)), 1);
    }
}

#[test]
fn null_handles_and_invalid_name_inputs_are_rejected() {
    assert_eq!(doc_enter(None), -1);
    assert!(doc_view(None).pixels.is_null());
    assert_eq!(doc_action(None, 0, 0, 0), -1);
    // SAFETY: explicit null sentinels, literals and writable stack storage.
    unsafe {
        doc_drop(ptr::null_mut());
        assert!(doc_open(ptr::null()).is_null());
        assert_eq!(name_valid(ptr::null()), 0);
        assert_eq!(stage_directory(ptr::null(), 0), -1);
        assert_eq!(publish_fd(-1, ptr::null()), -1);
        let mut out = [42; 4];
        for (seq, cap) in [(1, 3), (0, 4), (65537, 4)] {
            assert_ne!(
                make_name(
                    out.as_mut_ptr(),
                    cap,
                    c"{seq}".as_ptr(),
                    c"".as_ptr(),
                    c"".as_ptr(),
                    1,
                    1,
                    c"region".as_ptr(),
                    seq
                ),
                0
            );
            assert_eq!(out, [42; 4]);
        }
    }
}
