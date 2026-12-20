//! Visible SDR Desktop Duplication. All interfaces stay on the recording
//! worker. Output presents are sampled sequentially, not atomically.

use kirizen::{image::Layout, locale::tr, windows::Desktop};
use std::time::{Duration, Instant};
use windows::{
    Win32::{
        Foundation::{E_ACCESSDENIED, E_FAIL, E_INVALIDARG, E_OUTOFMEMORY, HMODULE},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_UNKNOWN,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, Result as Native},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CURSOR_SHOWING, CURSORINFO, GetCursorInfo};

type Rect = [i32; 4];

fn failure(error: windows::core::Error) -> String {
    let message = match error.code() {
        E_ACCESSDENIED => tr((
            "Screen capture denied or protected content detected.",
            "Захват экрана запрещён или обнаружено защищённое содержимое.",
        )),
        DXGI_ERROR_WAIT_TIMEOUT => tr((
            "Timed out waiting for the first desktop frame.",
            "Время ожидания первого кадра рабочего стола истекло.",
        )),
        _ => tr((
            "Desktop capture failed. Check the display configuration and access.",
            "Не удалось записать экран. Проверьте конфигурацию дисплеев и права доступа.",
        )),
    };
    format!("{message} (0x{:08X})", error.code().0)
}

fn intersection([x, y, r, b]: Rect, [l, t, u, v]: Rect) -> Option<Rect> {
    let (left, top, right, bottom) = (x.max(l), y.max(t), r.min(u), b.min(v));
    (left < right && top < bottom).then_some([left, top, right, bottom])
}

fn exclusion_error() -> String {
    tr((
        "Windows may have embedded the cursor in the desktop image. Enable cursor recording.",
        "Windows могла встроить указатель в изображение экрана. Включите запись указателя.",
    ))
    .into()
}

fn shown_cursor() -> Result<Option<[i32; 2]>, String> {
    let mut info = CURSORINFO {
        cbSize: size_of::<CURSORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: sized local output. The shared cursor handle is never used or owned.
    if unsafe { GetCursorInfo(&mut info) } == 0 {
        return Err(exclusion_error());
    }
    let p = info.ptScreenPos;
    Ok((info.flags & CURSOR_SHOWING != 0).then_some([p.x, p.y]))
}

pub struct Grabber {
    parts: Vec<Part>,
    context: ID3D11DeviceContext,
    factory: IDXGIFactory1,
    rect: Rect,
    stride: usize,
    previous: Vec<u8>,
    first: bool,
    cursor: bool,
    pointer: Pointer,
}

struct Part {
    bounds: Rect,
    source: D3D11_BOX,
    offset: usize,
    stage: ID3D11Texture2D,
    duplication: IDXGIOutputDuplication,
}

#[derive(Clone, Copy)]
enum WaitFor {
    Poll,
    Present(Instant),
    Pointer(Instant),
}

impl Grabber {
    pub fn new(desktop: &Desktop, rect: Rect, cursor: bool) -> Result<Self, String> {
        Self::open(desktop, rect, cursor).map_err(failure)
    }

    fn open(desktop: &Desktop, rect: Rect, cursor: bool) -> Native<Self> {
        let [x, y, r, b] = rect;
        let (left, top) = desktop.origin();
        if x < left
            || y < top
            || r <= x
            || b <= y
            || r.abs_diff(left) > desktop.layout().width()
            || b.abs_diff(top) > desktop.layout().height()
        {
            return Err(E_INVALIDARG.into());
        }
        let layout = Layout::packed(x.abs_diff(r), y.abs_diff(b)).map_err(|_| E_INVALIDARG)?;
        let mut previous = Vec::new();
        previous
            .try_reserve_exact(layout.byte_len())
            .map_err(|_| E_OUTOFMEMORY)?;
        previous.resize(layout.byte_len(), 0);

        // SAFETY: typed factory and adapter references are owned on this thread.
        // The validated desktop has at least one path and a single adapter LUID.
        let factory: IDXGIFactory1 = unsafe { CreateDXGIFactory1()? };
        let mut index = 0;
        let adapter = loop {
            // SAFETY: live factory, adapter and return-by-value descriptor.
            let adapter = unsafe { factory.EnumAdapters1(index)? };
            // SAFETY: the retained adapter owns the interface during this query.
            let id = unsafe { adapter.GetDesc1()? }.AdapterLuid;
            if (i64::from(id.HighPart) << 32 | i64::from(id.LowPart))
                == desktop.outputs()[0].adapter
            {
                break adapter;
            }
            index += 1;
        };
        let (mut device, mut context) = (None, None);
        // SAFETY: explicit adapter with UNKNOWN driver type, separate writable
        // slots receive owned COM references. Only this worker uses the context.
        unsafe {
            D3D11CreateDevice(
                &adapter,
                D3D_DRIVER_TYPE_UNKNOWN,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
        }
        let device = device.ok_or(E_FAIL)?;
        let context = context.ok_or(E_FAIL)?;
        let mut parts = Vec::new();
        for path in desktop.outputs() {
            let Some([l, t, u, v]) = intersection(rect, path.bounds) else {
                continue;
            };
            let [a, c, ..] = path.bounds;
            let source = D3D11_BOX {
                left: l.abs_diff(a),
                top: t.abs_diff(c),
                front: 0,
                right: u.abs_diff(a),
                bottom: v.abs_diff(c),
                back: 1,
            };
            let desc = D3D11_TEXTURE2D_DESC {
                Width: u.abs_diff(l),
                Height: v.abs_diff(t),
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC {
                    Count: 1,
                    Quality: 0,
                },
                Usage: D3D11_USAGE_STAGING,
                CPUAccessFlags: D3D11_CPU_ACCESS_READ.0 as u32,
                ..Default::default()
            };
            let mut stage = None;
            // SAFETY: writable output slot. The crop is fully overwritten
            // from a real present before the first CPU map.
            unsafe { device.CreateTexture2D(&desc, None, Some(&mut stage))? };
            let mut index = 0;
            let duplication = loop {
                // SAFETY: adapter and outputs are held throughout enumeration.
                let output = unsafe { adapter.EnumOutputs(index)? };
                // SAFETY: owned output, synchronous descriptor query.
                let desc = unsafe { output.GetDesc()? };
                let area = desc.DesktopCoordinates;
                if desc.AttachedToDesktop.as_bool()
                    && desc.Rotation == DXGI_MODE_ROTATION_IDENTITY
                    && [area.left, area.top, area.right, area.bottom] == path.bounds
                {
                    let output: IDXGIOutput1 = output.cast()?;
                    // SAFETY: the device was created on this output's adapter.
                    break unsafe { output.DuplicateOutput(&device)? };
                }
                index += 1;
            };
            parts.push(Part {
                bounds: path.bounds,
                source,
                offset: t.abs_diff(y) as usize * layout.stride() + l.abs_diff(x) as usize * 4,
                stage: stage.ok_or(E_FAIL)?,
                duplication,
            });
        }
        if kirizen::windows::discover().as_ref() != Ok(desktop) {
            return Err(DXGI_ERROR_ACCESS_LOST.into());
        }
        Ok(Self {
            parts,
            context,
            factory,
            rect,
            stride: layout.stride(),
            previous,
            first: true,
            cursor,
            pointer: Pointer::default(),
        })
    }

    /// Always fills a packed top-down frame on success. A false result means
    /// the last composed frame was repeated. Discard the session on any error.
    pub fn read(&mut self, dst: &mut [u8]) -> Result<bool, String> {
        if dst.len() != self.previous.len() {
            return Err(failure(E_INVALIDARG.into()));
        }
        let deadline = self.first.then(|| Instant::now() + Duration::from_secs(2));
        let wait = deadline.map_or(WaitFor::Poll, WaitFor::Present);
        let mut changed = false;
        for part in &self.parts {
            changed |= part
                .acquire(&self.context, &mut self.pointer, self.cursor, wait)
                .map_err(failure)?;
        }
        // A timeout only reuses previously checked pixels.
        if changed && !self.cursor {
            self.exclude_cursor(deadline)?;
        }
        // SAFETY: factory retained on this worker. Invalidate cached frames on loss.
        if !unsafe { self.factory.IsCurrent() }.as_bool() {
            return Err(failure(DXGI_ERROR_ACCESS_LOST.into()));
        }
        if !changed {
            dst.copy_from_slice(&self.previous);
            return Ok(false);
        }
        for part in &self.parts {
            part.pack(&self.context, self.stride, dst)
                .map_err(failure)?;
        }
        if self.cursor {
            self.pointer
                .draw(self.rect, self.stride, dst)
                .map_err(failure)?;
        }
        if !self.first && self.previous == dst {
            return Ok(false);
        }
        self.previous.copy_from_slice(dst);
        self.first = false;
        Ok(true)
    }

    fn exclude_cursor(&mut self, deadline: Option<Instant>) -> Result<(), String> {
        let Some(pos) = shown_cursor()? else {
            return Ok(());
        };
        let Some(part) = self
            .parts
            .iter()
            .find(|p| self.pointer.unconfirmed(p.bounds, pos))
        else {
            return Ok(());
        };
        // The first present can precede the first pointer-only notification.
        // Keep the frame private and use only the remaining startup budget.
        let end = deadline.ok_or_else(exclusion_error)?;
        #[cfg(all(test, feature = "timing"))]
        let start = Instant::now();
        let result = part.acquire(
            &self.context,
            &mut self.pointer,
            false,
            WaitFor::Pointer(end),
        );
        #[cfg(all(test, feature = "timing"))]
        println!(
            "cursor_wait_ms={} separate={}",
            start.elapsed().as_millis(),
            self.pointer.owner == Some(part.bounds)
        );
        if let Err(e) = result {
            return Err(if e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                exclusion_error()
            } else {
                failure(e)
            });
        }
        if let Some(pos) = shown_cursor()?
            && self
                .parts
                .iter()
                .any(|p| self.pointer.unconfirmed(p.bounds, pos))
        {
            return Err(exclusion_error());
        }
        Ok(())
    }
}

impl Part {
    fn acquire(
        &self,
        context: &ID3D11DeviceContext,
        pointer: &mut Pointer,
        cursor: bool,
        until: WaitFor,
    ) -> Native<bool> {
        let deadline = match until {
            WaitFor::Poll => None,
            WaitFor::Present(end) | WaitFor::Pointer(end) => Some(end),
        };
        loop {
            let wait = if let Some(end) = deadline {
                let left = end.saturating_duration_since(Instant::now()).as_millis() as u32;
                if left == 0 {
                    return Err(DXGI_ERROR_WAIT_TIMEOUT.into());
                }
                left
            } else {
                0
            };
            let mut info = DXGI_OUTDUPL_FRAME_INFO::default();
            let mut resource = None;
            // SAFETY: exclusive worker, no frame outstanding, writable result slots.
            if let Err(e) = unsafe {
                self.duplication
                    .AcquireNextFrame(wait, &mut info, &mut resource)
            } {
                return if deadline.is_none() && e.code() == DXGI_ERROR_WAIT_TIMEOUT {
                    Ok(false)
                } else {
                    Err(e)
                };
            }
            let result = (|| -> Native<bool> {
                if info.ProtectedContentMaskedOut.as_bool() {
                    return Err(E_ACCESSDENIED.into());
                }
                pointer.update(self, &info, cursor)?;
                if info.LastPresentTime == 0 {
                    return Ok(cursor
                        && (info.LastMouseUpdateTime != 0 || info.PointerShapeBufferSize != 0));
                }
                let image: ID3D11Texture2D = resource.as_ref().ok_or(E_FAIL)?.cast()?;
                let mut desc = D3D11_TEXTURE2D_DESC::default();
                // SAFETY: live acquired texture and writable descriptor on this thread.
                unsafe { image.GetDesc(&mut desc) };
                let [x, y, r, b] = self.bounds;
                if desc.Width != x.abs_diff(r)
                    || desc.Height != y.abs_diff(b)
                    || desc.Format != DXGI_FORMAT_B8G8R8A8_UNORM
                    || desc.SampleDesc.Count != 1
                    || desc.MipLevels != 1
                    || desc.ArraySize != 1
                {
                    return Err(DXGI_ERROR_ACCESS_LOST.into());
                }
                // SAFETY: same device and format. The checked output intersection
                // fits this texture and exactly covers staging subresource zero.
                // Submit before ReleaseFrame. Only the private stage is mapped later.
                unsafe {
                    context.CopySubresourceRegion(
                        &self.stage,
                        0,
                        0,
                        0,
                        0,
                        &image,
                        0,
                        Some(&self.source),
                    );
                }
                Ok(true)
            })();
            drop(resource);
            // SAFETY: exactly one matching acquire. All fallible uses of the
            // surface above finish before releasing, including error paths.
            unsafe { self.duplication.ReleaseFrame()? };
            let changed = result?;
            let ready = match until {
                WaitFor::Poll => true,
                WaitFor::Present(_) => info.LastPresentTime != 0,
                WaitFor::Pointer(_) => pointer.owner == Some(self.bounds),
            };
            if ready {
                return Ok(changed);
            }
        }
    }

    fn pack(&self, context: &ID3D11DeviceContext, stride: usize, dst: &mut [u8]) -> Native<()> {
        let mut map = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: exclusive context, CPU-readable stage. Map synchronizes the
        // submitted copy, and a timeout leaves the last completed crop intact.
        unsafe { context.Map(&self.stage, 0, D3D11_MAP_READ, 0, Some(&mut map))? };
        let pitch = map.RowPitch as usize;
        let row = (self.source.right - self.source.left) as usize * 4;
        let rows = (self.source.bottom - self.source.top) as usize;
        let valid = !map.pData.is_null() && pitch >= row;
        if valid {
            for y in 0..rows {
                let start = self.offset + y * stride;
                // SAFETY: descriptor guarantees rows of at least row bytes.
                // Borrow only copied pixels, excluding pitch padding, until Unmap.
                let pixels = unsafe {
                    std::slice::from_raw_parts(map.pData.cast::<u8>().add(y * pitch), row)
                };
                dst[start..start + row].copy_from_slice(pixels);
            }
        }
        // SAFETY: successful Map, all temporary slices expired on this thread.
        unsafe { context.Unmap(&self.stage, 0) };
        if valid { Ok(()) } else { Err(E_FAIL.into()) }
    }
}

#[derive(Default)]
struct Pointer {
    time: i64,
    owner: Option<Rect>,
    position: Option<[i32; 2]>,
    shape: DXGI_OUTDUPL_POINTER_SHAPE_INFO,
    bytes: Vec<u8>,
}

impl Pointer {
    fn unconfirmed(&self, bounds: Rect, [x, y]: [i32; 2]) -> bool {
        let [l, t, r, b] = bounds;
        (l..r).contains(&x) && (t..b).contains(&y) && self.owner != Some(bounds)
    }

    // Return whether this output can also supply a replacement shape.
    fn update_position(&mut self, bounds: Rect, info: &DXGI_OUTDUPL_FRAME_INFO) -> bool {
        let time = info.LastMouseUpdateTime;
        if time == 0 {
            return self.owner.is_none_or(|o| o == bounds);
        }
        self.move_to(bounds, time, info.PointerPosition)
    }

    fn update(&mut self, part: &Part, info: &DXGI_OUTDUPL_FRAME_INFO, draw: bool) -> Native<()> {
        let current = self.update_position(part.bounds, info);
        let len = info.PointerShapeBufferSize as usize;
        if !draw || !current || len == 0 {
            return Ok(());
        }
        if len > 1024 * 1024 {
            return Err(E_INVALIDARG.into());
        }
        self.bytes
            .try_reserve_exact(len.saturating_sub(self.bytes.len()))
            .map_err(|_| E_OUTOFMEMORY)?;
        self.bytes.resize(len, 0);
        let mut used = 0;
        // SAFETY: this worker owns a live acquisition. Slots are distinct and
        // writable. The byte allocation covers the advertised buffer exactly.
        unsafe {
            part.duplication.GetFramePointerShape(
                info.PointerShapeBufferSize,
                self.bytes.as_mut_ptr().cast(),
                &mut used,
                &mut self.shape,
            )?;
        }
        if used as usize > len {
            return Err(E_FAIL.into());
        }
        self.bytes.truncate(used as usize);
        Ok(())
    }

    fn move_to(&mut self, bounds: Rect, time: i64, pos: DXGI_OUTDUPL_POINTER_POSITION) -> bool {
        // Only the owning output can hide the pointer. A late notification
        // from the previous monitor must not erase a newer visible pointer.
        let visible = pos.Visible.as_bool();
        if time <= 0 || time < self.time || (!visible && self.owner.is_some_and(|o| o != bounds)) {
            return false;
        }
        if visible {
            // DXGI already supplies the shape's top-left, relative to the output.
            // HotSpot describes the click position and is not subtracted again.
            self.position = Some([
                bounds[0].saturating_add(pos.Position.x),
                bounds[1].saturating_add(pos.Position.y),
            ]);
            self.owner = Some(bounds);
            self.time = time;
        } else if self.owner == Some(bounds) {
            self.position = None;
            self.owner = None;
            self.time = time;
        }
        true
    }

    fn draw(&self, rect: Rect, stride: usize, dst: &mut [u8]) -> Native<()> {
        let Some([px, py]) = self.position else {
            return Ok(());
        };
        let s = &self.shape;
        let kind = DXGI_OUTDUPL_POINTER_SHAPE_TYPE(s.Type as i32);
        let mono = kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME;
        let masked = kind == DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR;
        let pitch = s.Pitch as usize;
        let width = s.Width as usize;
        let height = s.Height as usize;
        let row = if mono { width.div_ceil(8) } else { width * 4 };
        if (!mono && !masked && kind != DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR)
            || width == 0
            || height == 0
            || (mono && !height.is_multiple_of(2))
            || pitch < row
            || height * pitch > self.bytes.len()
        {
            return Err(E_INVALIDARG.into());
        }
        let h = if mono { height / 2 } else { height };
        let area = [
            px,
            py,
            px.saturating_add_unsigned(s.Width),
            py.saturating_add_unsigned(h as u32),
        ];
        let Some([left, top, right, bottom]) = intersection(rect, area) else {
            return Ok(());
        };
        for y in top..bottom {
            let line = y.abs_diff(py) as usize * pitch;
            let out = y.abs_diff(rect[1]) as usize * stride;
            for x in left..right {
                let col = x.abs_diff(px) as usize;
                let i = out + x.abs_diff(rect[0]) as usize * 4;
                let pixel = &mut dst[i..i + 3];
                if mono {
                    // Packed AND mask on top, XOR mask below. MSB first.
                    let bit = 0x80 >> (col % 8);
                    let byte = line + col / 8;
                    let and = self.bytes[byte] & bit != 0;
                    let xor = self.bytes[byte + h * pitch] & bit != 0;
                    for c in pixel {
                        if !and {
                            *c = 0;
                        }
                        if xor {
                            *c = !*c;
                        }
                    }
                } else {
                    let offset = line + col * 4;
                    let src = &self.bytes[offset..offset + 4];
                    let alpha = u32::from(src[3]);
                    for (c, &v) in pixel.iter_mut().zip(src) {
                        *c = if masked {
                            if alpha == 0 { v } else { *c ^ v }
                        } else {
                            ((alpha * u32::from(v) + (255 - alpha) * u32::from(*c) + 127) / 255)
                                as u8
                        };
                    }
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::POINT;

    #[test]
    fn signed_crop_has_no_seam_overlap() {
        let crop = [-5, -2, 8, 3];
        assert_eq!(intersection(crop, [-100, -20, 0, 40]), Some([-5, -2, 0, 3]));
        assert_eq!(intersection(crop, [0, -20, 100, 40]), Some([0, -2, 8, 3]));
        assert_eq!(intersection(crop, [8, -20, 100, 40]), None);
    }

    #[test]
    fn moving_pointer_uses_output_origin_and_ignores_stale_hides() {
        let left = [-100, -20, 0, 40];
        let right = [0, -20, 100, 40];
        let mut p = Pointer::default();
        let pos = DXGI_OUTDUPL_POINTER_POSITION {
            Visible: true.into(),
            Position: POINT { x: 98, y: 21 },
        };
        assert!(p.move_to(left, 9, pos));
        assert_eq!(p.position, Some([-2, 1]));
        assert!(p.move_to(right, 10, pos));
        assert!(!p.move_to(left, 11, Default::default()));
        assert!(!p.move_to(left, 9, pos));
        assert_eq!(p.position, Some([98, 1]));
        assert!(p.move_to(right, 12, Default::default()));
        assert_eq!(p.position, None);
    }

    #[test]
    fn exclusion_requires_a_visible_update_from_the_cursor_output() {
        let left = [-100, -20, 0, 40];
        let right = [0, -20, 100, 40];
        let visible = DXGI_OUTDUPL_POINTER_POSITION {
            Visible: true.into(),
            Position: POINT { x: 0, y: 0 },
        };
        let mut p = Pointer::default();
        assert!(p.unconfirmed(left, [-100, -20]));
        assert!(!p.unconfirmed(left, [0, 0]));
        assert!(!p.unconfirmed(left, [-1, 40]));
        assert!(!p.move_to(left, 0, visible));
        assert!(p.unconfirmed(left, [-1, 0]));
        assert!(p.move_to(right, 7, visible));
        assert!(p.unconfirmed(left, [-1, 0]));
        assert!(!p.unconfirmed(right, [0, 0]));
        assert!(p.move_to(left, 8, visible));
        assert!(!p.unconfirmed(left, [-1, 0]));
        assert!(p.move_to(left, 9, Default::default()));
        assert!(p.unconfirmed(left, [-1, 0]));
    }

    #[test]
    fn shape_only_updates_do_not_move_or_replace_another_outputs_pointer() {
        let left = [-100, -20, 0, 40];
        let right = [0, -20, 100, 40];
        let mut p = Pointer::default();
        let visible = DXGI_OUTDUPL_POINTER_POSITION {
            Visible: true.into(),
            Position: POINT { x: 98, y: 0 },
        };
        assert!(p.move_to(left, 9, visible));
        let mut update = DXGI_OUTDUPL_FRAME_INFO {
            PointerShapeBufferSize: 64,
            ..Default::default()
        };
        assert!(!p.update_position(right, &update));
        assert!(p.update_position(left, &update));
        update.LastMouseUpdateTime = 8;
        assert!(!p.update_position(left, &update));
        assert_eq!(p.position, Some([-2, -20]));
        assert_eq!(p.time, 9);
    }

    #[test]
    fn clipped_color_shape_ignores_hotspot_and_padding() {
        let mut pointer = Pointer {
            position: Some([-2, 0]),
            shape: DXGI_OUTDUPL_POINTER_SHAPE_INFO {
                Type: DXGI_OUTDUPL_POINTER_SHAPE_TYPE_COLOR.0 as u32,
                Width: 2,
                Height: 1,
                Pitch: 12,
                HotSpot: POINT { x: 1, y: 0 },
            },
            bytes: vec![0, 0, 0, 255, 255, 100, 0, 128, 1, 2, 3, 4],
            ..Default::default()
        };
        let mut dst = [0, 0, 255, 17];
        pointer.draw([-1, 0, 0, 1], 4, &mut dst).unwrap();
        assert_eq!(dst, [128, 50, 127, 17]);
        pointer.bytes.pop();
        assert!(pointer.draw([-1, 0, 0, 1], 4, &mut dst).is_err());
    }

    #[test]
    fn monochrome_and_masked_color_preserve_reserved_channel() {
        let mut pointer = Pointer {
            position: Some([0, 0]),
            shape: DXGI_OUTDUPL_POINTER_SHAPE_INFO {
                Type: DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MONOCHROME.0 as u32,
                Width: 4,
                Height: 2,
                Pitch: 1,
                ..Default::default()
            },
            bytes: vec![0b00110000, 0b01010000],
            ..Default::default()
        };
        let mut dst = [42; 16];
        pointer.draw([0, 0, 4, 1], 16, &mut dst).unwrap();
        assert_eq!(
            dst,
            [
                0, 0, 0, 42, 255, 255, 255, 42, 42, 42, 42, 42, 213, 213, 213, 42
            ]
        );
        pointer.shape.Type = DXGI_OUTDUPL_POINTER_SHAPE_TYPE_MASKED_COLOR.0 as u32;
        pointer.shape.Width = 2;
        pointer.shape.Height = 1;
        pointer.shape.Pitch = 8;
        pointer.bytes = vec![1, 2, 3, 0, 255, 0, 255, 255];
        pointer.draw([0, 0, 4, 1], 16, &mut dst).unwrap();
        assert_eq!(&dst[..8], &[1, 2, 3, 42, 0, 255, 0, 42]);
    }
}
