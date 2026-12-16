//! Two cached textures and one flip chain. The CPU never reads back overlay pixels.

use crate::pixels::{Bounds, LABEL, LABEL_W, edges};
use kirizen_graphics::tick;
use serde_json::{Value, json};
use windows::{
    Win32::{
        Foundation::{E_FAIL, HMODULE, HWND, S_OK},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Error, Interface, Result},
};

// Field order releases dependent views before their buffers and the swap chain.
// All COM calls and releases run on the window thread while its HWND is live.
pub struct Flip {
    view: ID3D11RenderTargetView,
    back: ID3D11Texture2D,
    original: ID3D11Texture2D,
    dimmed: ID3D11Texture2D,
    context: ID3D11DeviceContext1,
    chain: IDXGISwapChain1,
}

fn region([left, top, right, bottom]: Bounds) -> D3D11_BOX {
    D3D11_BOX {
        left,
        top,
        front: 0,
        right,
        bottom,
        back: 1,
    }
}

impl Flip {
    pub fn new(
        hwnd: HWND,
        width: u32,
        height: u32,
        original: &[u8],
        dimmed: &[u8],
        log: &mut Value,
    ) -> Result<Self> {
        let samples = DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        };
        let format = DXGI_FORMAT_B8G8R8A8_UNORM;
        let mut device = None;
        log["device_start"] = json!(tick());
        // SAFETY: Hardware default adapter, live out parameters, one owner
        // thread. Device and context retain their COM references.
        let (device, context) = unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device = device.ok_or(E_FAIL)?;
            let context: ID3D11DeviceContext1 = device.GetImmediateContext()?.cast()?;
            (device, context)
        };
        log["device_end"] = json!(tick());
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: width,
            Height: height,
            Format: format,
            SampleDesc: samples,
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_NONE,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        log["swap_start"] = json!(tick());
        // SAFETY: Factory belongs to this device. The opaque top-level HWND
        // outlives the chain, no resize is allowed, and there is no GDI drawing
        // on this HWND. D3D11 keeps logical back buffer 0 across flip presents.
        let (chain, back, view) = unsafe {
            let adapter = device.cast::<IDXGIDevice>()?.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            let back: ID3D11Texture2D = chain.GetBuffer(0)?;
            let mut view = None;
            device.CreateRenderTargetView(&back, None, Some(&mut view))?;
            (chain, back, view.ok_or(E_FAIL)?)
        };
        log["swap_end"] = json!(tick());
        let upload = |pixels: &[u8]| -> Result<ID3D11Texture2D> {
            let desc = D3D11_TEXTURE2D_DESC {
                Width: width,
                Height: height,
                MipLevels: 1,
                ArraySize: 1,
                Format: format,
                SampleDesc: samples,
                Usage: D3D11_USAGE_DEFAULT,
                ..Default::default()
            };
            let mut out = None;
            if pixels.len() != width as usize * height as usize * 4 {
                return Err(Error::new(E_FAIL, "texture length"));
            }
            let data = D3D11_SUBRESOURCE_DATA {
                pSysMem: pixels.as_ptr().cast(),
                SysMemPitch: width * 4,
                SysMemSlicePitch: 0,
            };
            // SAFETY: One tightly packed top-down BGRA subresource, validated
            // size and bounded dimensions. D3D copies before the borrow ends.
            unsafe { device.CreateTexture2D(&desc, Some(&data), Some(&mut out))? };
            Ok(out.ok_or(E_FAIL)?)
        };
        log["upload_start"] = json!(tick());
        let original = upload(original)?;
        let dimmed = upload(dimmed)?;
        log["upload_end"] = json!(tick());
        Ok(Self {
            view,
            back,
            original,
            dimmed,
            context,
            chain,
        })
    }

    pub fn compose(&self, rect: Bounds, text: &[u8]) {
        assert_eq!(text.len(), (LABEL_W * (LABEL[3] - LABEL[1]) * 4) as usize);
        // SAFETY: All textures have identical dimensions, format and sample count.
        // Selection is clipped to the fixed surface. The label fits in every
        // accepted fixture. Immediate-context operations are ordered. The CPU
        // label lives until UpdateSubresource has copied its source bytes.
        unsafe {
            self.context.CopyResource(&self.back, &self.dimmed);
            if rect[0] < rect[2] {
                self.context.CopySubresourceRegion(
                    &self.back,
                    0,
                    rect[0],
                    rect[1],
                    0,
                    &self.original,
                    0,
                    Some(&region(rect)),
                );
                self.context
                    .ClearView(&self.view, &[1.0; 4], Some(&edges(rect)));
            }
            self.context.UpdateSubresource(
                &self.back,
                0,
                Some(&region(LABEL)),
                text.as_ptr().cast(),
                LABEL_W * 4,
                0,
            );
        }
    }

    pub fn present(&self) -> Result<()> {
        // SAFETY: Only one swap chain owns this HWND, the full back buffer has
        // been written, and all calls use the device's immediate context.
        let status = unsafe { self.chain.Present(1, DXGI_PRESENT(0)) };
        status.ok()?;
        if status != S_OK {
            return Err(Error::new(E_FAIL, format!("Present status {status:?}")));
        }
        Ok(())
    }
}
