use windows::Win32::System::Performance::QueryPerformanceCounter;

pub fn tick() -> i64 {
    let mut counter = 0;
    // SAFETY: QPC writes to a live, exclusively borrowed i64.
    unsafe { QueryPerformanceCounter(&mut counter) }.expect("QPC");
    counter
}

// Blue and green encode the low coordinate bytes. Red distinguishes 256px
// blocks, so a one-byte shift, flipped row or stale index changes the oracle.
pub fn pixel(x: u32, y: u32, index: u32) -> [u8; 4] {
    [
        x as u8,
        y as u8,
        (index.wrapping_add(x >> 8).wrapping_add((y >> 8) * 17)) as u8,
        255,
    ]
}

pub fn scene(w: u32, h: u32, index: u32) -> Vec<u8> {
    assert!((1..=8192).contains(&w) && (1..=4320).contains(&h));
    let mut bytes = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            bytes.extend_from_slice(&pixel(x, y, index));
        }
    }
    bytes
}
