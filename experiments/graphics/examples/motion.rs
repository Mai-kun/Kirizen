//! Synthetic presenter for the guarded 1080p recorder comparison only.
//! No capture, external pixel pointers, input injection or persistent state.

use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::{E_FAIL, HMODULE, HWND, S_OK},
        Graphics::{
            Direct3D::D3D_DRIVER_TYPE_HARDWARE,
            Direct3D11::*,
            Dxgi::{Common::*, *},
        },
        UI::WindowsAndMessaging::GetWindowThreadProcessId,
    },
    core::{Interface, Result},
};

const WIDTH: usize = 1920;
const HEIGHT: usize = 1080;

fn update(image: &mut [u8], id: u32) {
    let gray = id ^ (id >> 1);
    for (y, row) in image
        .as_chunks_mut::<{ WIDTH * 4 }>()
        .0
        .iter_mut()
        .enumerate()
    {
        let t = (y + 3 * id as usize) as u8;
        let green = 64 + t.min(255 - t);
        for pixel in row.as_chunks_mut::<4>().0 {
            pixel[1] = green;
        }
        if y < 64 {
            for (bit, cell) in row[..384 * 4]
                .as_chunks_mut::<128>()
                .0
                .iter_mut()
                .enumerate()
            {
                for pixel in cell.as_chunks_mut::<4>().0 {
                    pixel[1] = 64 + 128 * ((gray >> bit) & 1) as u8;
                }
            }
        }
    }
}

struct Motion {
    hwnd: HWND,
    back: ID3D11Texture2D,
    context: ID3D11DeviceContext,
    chain: IDXGISwapChain1,
    pixels: Vec<u8>,
}

impl Motion {
    fn new(hwnd: HWND) -> Result<Self> {
        let mut device = None;
        let mut context = None;
        let desc = DXGI_SWAP_CHAIN_DESC1 {
            Width: WIDTH as u32,
            Height: HEIGHT as u32,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
            BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
            BufferCount: 2,
            Scaling: DXGI_SCALING_NONE,
            SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
            AlphaMode: DXGI_ALPHA_MODE_IGNORE,
            ..Default::default()
        };
        // SAFETY: Live writable outputs, default hardware adapter and a
        // dedicated fixed-size popup kept alive until motion_close.
        unsafe {
            D3D11CreateDevice(
                None,
                D3D_DRIVER_TYPE_HARDWARE,
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                Some(&mut context),
            )?;
            let device = device.ok_or(E_FAIL)?;
            let dxgi = device.cast::<IDXGIDevice1>()?;
            dxgi.SetMaximumFrameLatency(1)?;
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let chain = factory.CreateSwapChainForHwnd(&device, hwnd, &desc, None, None)?;
            factory.MakeWindowAssociation(hwnd, DXGI_MWA_NO_ALT_ENTER)?;
            Ok(Self {
                hwnd,
                back: chain.GetBuffer(0)?,
                context: context.ok_or(E_FAIL)?,
                chain,
                pixels: kirizen_graphics::scene(WIDTH as u32, HEIGHT as u32, 37),
            })
        }
    }

    fn present(&mut self, id: u32) -> bool {
        update(&mut self.pixels, id);
        // SAFETY: Entire packed BGRA surface matches logical buffer zero.
        // UpdateSubresource snapshots the CPU bytes before they can change.
        // The immediate context, chain and window stay on the calling thread.
        unsafe {
            self.context.UpdateSubresource(
                &self.back,
                0,
                None,
                self.pixels.as_ptr().cast(),
                WIDTH as u32 * 4,
                0,
            );
            self.chain.Present(1, DXGI_PRESENT(0)) == S_OK
        }
    }
}

thread_local! {
    static ACTIVE: RefCell<Option<Motion>> = const { RefCell::new(None) };
}

// SAFETY: Unique C symbols in this private, explicitly loaded test DLL.
// The caller passes only integers. Never accept a foreign HWND.
#[unsafe(no_mangle)]
pub extern "system" fn motion_present(window: usize, id: u32) -> i32 {
    let hwnd = HWND(window as *mut _);
    let mut pid = 0;
    // SAFETY: The OS validates the opaque handle. pid is a live output.
    unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
    if pid != std::process::id() || id >= 4096 {
        return 0;
    }
    ACTIVE.with_borrow_mut(|slot| {
        if slot.is_none() && id == 0 {
            *slot = Motion::new(hwnd).ok();
        }
        i32::from(
            slot.as_mut()
                .is_some_and(|m| m.hwnd == hwnd && m.present(id)),
        )
    })
}

// SAFETY: Unique symbol with no parameters. The owner calls it on the
// presenting thread before destroying the HWND or releasing the DLL.
#[unsafe(no_mangle)]
pub extern "system" fn motion_close() {
    ACTIVE.set(None);
}

#[test]
fn complete_rgb_signature() {
    let mut image = kirizen_graphics::scene(1920, 1080, 37);
    for n in [0u32, 1, 21, 4095, 0] {
        update(&mut image, n);
        for (i, p) in image.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i % WIDTH, i / WIDTH);
            let phase = (y + 3 * n as usize) % 256;
            let g = if x < 384 && y < 64 {
                64 + 128 * (((n ^ (n / 2)) >> (x / 32)) & 1) as usize
            } else {
                64 + phase.min(255 - phase)
            };
            assert_eq!(
                *p,
                [x as u8, g as u8, (37 + x / 256 + 17 * (y / 256)) as u8, 255]
            );
        }
    }
}
