//! Opaque frames with a local adaptive palette, streamed directly to disk.
use crate::file::{Finalized, failed};
use gif::{Encoder, Frame, Repeat};
use std::{fs::File, io::BufWriter, os::windows::fs::OpenOptionsExt, path::Path};
use windows_sys::Win32::{
    Foundation::GENERIC_WRITE,
    Storage::FileSystem::{DELETE, FILE_READ_ATTRIBUTES},
};

pub struct Animation {
    stream: Encoder<BufWriter<File>>,
    w: u16,
    h: u16,
    speed: i32,
}
impl Animation {
    pub fn open(
        path: &Path,
        w: u32,
        h: u32,
        quality: bool,
        recovery: &crate::file::Recovery,
    ) -> Result<Self, String> {
        let (w, h) = (w as u16, h as u16);
        let file = File::options()
            .access_mode(GENERIC_WRITE | DELETE | FILE_READ_ATTRIBUTES)
            .create_new(true)
            .write(true)
            .share_mode(0)
            .open(path)
            .map_err(crate::file::create_error)?;
        recovery.created(path, &file);
        let mut stream = Encoder::new(BufWriter::new(file), w, h, &[]).map_err(|_| failed())?;
        stream.set_repeat(Repeat::Infinite).map_err(|_| failed())?;
        Ok(Self {
            stream,
            w,
            h,
            speed: if quality { 5 } else { 25 },
        })
    }
    pub fn frame(&mut self, src: &[u8], start: i64, end: i64) -> Result<(), String> {
        let count = usize::from(self.w) * usize::from(self.h);
        if src.len() != count * 4 {
            return Err(failed());
        }
        let mut rgb = Vec::with_capacity(count * 3);
        for p in src.as_chunks::<4>().0 {
            rgb.extend([p[2], p[1], p[0]])
        }
        let mut frame = Frame::from_rgb_speed(self.w, self.h, &rgb, self.speed);
        // Round absolute boundaries so the 10ms GIF clock never accumulates drift.
        let cs = |t: i64| (t + 50_000) / 100_000;
        frame.delay = (cs(end) - cs(start)).try_into().map_err(|_| failed())?;
        self.stream.write_frame(&frame).map_err(|_| failed())
    }
    pub fn finish(self) -> Result<Finalized, String> {
        // Write the trailer and flush BufWriter without closing the stage.
        let writer = self.stream.into_inner().map_err(|_| failed())?;
        writer
            .into_inner()
            .map(Finalized::Gif)
            .map_err(|_| failed())
    }
}
