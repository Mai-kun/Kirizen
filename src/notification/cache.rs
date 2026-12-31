//! Per-executable, private snapshots and authenticated local recording references.
use flate2::{Compression, read::ZlibDecoder, write::ZlibEncoder};
use kirizen::{
    export::pin_local_parent,
    image::{ImageView, Layout, OwnedImage},
};
use ring::{
    aead::{AES_128_GCM, Aad, LessSafeKey, Nonce, UnboundKey},
    digest::{Context, SHA256},
    rand::{SecureRandom, SystemRandom},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_READ, FILE_SHARE_WRITE,
};

const MAX_COUNT: usize = 16;
const MAX_BYTES: u64 = 128 << 20;
const TTL: Duration = Duration::from_secs(60 * 60);
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;
const HEADER: usize = 33;

pub(super) fn path() -> io::Result<PathBuf> {
    let root = std::env::var_os("LOCALAPPDATA").ok_or(INVALID)?;
    Ok(PathBuf::from(root)
        .join("Kirizen")
        .join("Notifications")
        .join(super::identity().ok_or(INVALID)?))
}

fn pin(file: &Path) -> io::Result<Vec<File>> {
    pin_local_parent(file).map_err(|_| INVALID.into())
}

pub(super) fn directory() -> io::Result<PathBuf> {
    let dir = path()?;
    // Pin each existing parent before creating the next component. The
    // portable app also uses local AppData, never a removable program folder.
    for entry in dir
        .ancestors()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let _parents = pin(entry)?;
        match fs::create_dir(entry) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    pin(&dir.join("lock"))?;
    Ok(dir)
}

struct Cache {
    root: PathBuf,
    _parents: Vec<File>,
    _lock: File,
}
impl Cache {
    fn open(root: PathBuf) -> io::Result<Self> {
        let lock = root.join("lock");
        let parents = pin(&lock)?;
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(lock)?;
        if file.metadata()?.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            return Err(INVALID.into());
        }
        let start = std::time::Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => break,
                Err(std::fs::TryLockError::WouldBlock)
                    if start.elapsed() < Duration::from_secs(3) =>
                {
                    std::thread::sleep(Duration::from_millis(15))
                }
                Err(e) => return Err(e.into()),
            }
        }
        Ok(Self {
            root,
            _parents: parents,
            _lock: file,
        })
    }

    fn prune(&self, now: SystemTime, reserve: u64, clear: bool) -> io::Result<()> {
        if reserve > MAX_BYTES {
            return Err(INVALID.into());
        }
        let mut files = Vec::new();
        let mut used = reserve;
        for entry in fs::read_dir(&self.root)? {
            let entry = entry?;
            let name = entry.file_name();
            if !name
                .to_str()
                .and_then(|n| n.strip_suffix(".kzc"))
                .is_some_and(super::valid)
            {
                continue;
            }
            let m = entry.metadata()?;
            if !m.is_file() || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                continue;
            }
            let written = m.modified()?;
            if clear || m.len() <= HEADER as u64 || !fresh(now, written) {
                fs::remove_file(entry.path())?;
            } else {
                used = used.checked_add(m.len()).ok_or(INVALID)?;
                files.push((written, entry.path(), m.len()));
            }
        }
        files.sort_unstable();
        let mut count = files.len() + usize::from(reserve > 0);
        for (_, path, size) in files {
            if used <= MAX_BYTES && count <= MAX_COUNT {
                break;
            }
            fs::remove_file(path)?;
            count -= 1;
            used -= size;
        }
        Ok(())
    }

    fn record(&self, id: &str) -> PathBuf {
        self.root.join(format!("{}.kzc", token(id.as_bytes())))
    }

    fn put(&self, mut data: Vec<u8>) -> io::Result<String> {
        // Only the expiring, non-mirrored Windows notification keeps the
        // random capability. A leftover cache file alone contains no pixels
        // in the clear. Never log the token or put it on the command line.
        let mut bytes = [0u8; 16];
        SystemRandom::new().fill(&mut bytes).map_err(|_| INVALID)?;
        let id = format!("{:032x}", u128::from_be_bytes(bytes));
        let nonce = Nonce::try_assume_unique_for_key(&data[..12]).map_err(|_| INVALID)?;
        let tag = key(&bytes)?
            .seal_in_place_separate_tag(nonce, Aad::empty(), &mut data[12..])
            .map_err(|_| INVALID)?;
        data.extend(tag.as_ref());
        self.prune(SystemTime::now(), data.len() as u64, false)?;
        let path = self.record(&id);
        let mut f = File::create_new(&path)?;
        if let Err(e) = f.write_all(&data) {
            drop(f);
            let _ = fs::remove_file(path);
            return Err(e);
        }
        Ok(id)
    }

    fn read(&self, id: &str, now: SystemTime) -> io::Result<Entry> {
        if !super::valid(id) {
            return Err(INVALID.into());
        }
        self.prune(now, 0, false)?;
        let f = OpenOptions::new()
            .read(true)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .share_mode(FILE_SHARE_READ)
            .open(self.record(id))?;
        let m = f.metadata()?;
        if !m.is_file()
            || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
            || m.len() > MAX_BYTES
        {
            return Err(INVALID.into());
        }
        let mut data = Vec::new();
        f.take(MAX_BYTES + 1).read_to_end(&mut data)?;
        if data.len() <= HEADER {
            return Err(INVALID.into());
        }
        let bytes = u128::from_str_radix(id, 16)
            .map_err(|_| INVALID)?
            .to_be_bytes();
        let nonce = Nonce::try_assume_unique_for_key(&data[..12]).map_err(|_| INVALID)?;
        let length = key(&bytes)?
            .open_in_place(nonce, Aad::empty(), &mut data[12..])
            .map_err(|_| INVALID)?
            .len();
        data.truncate(12 + length);
        decode_entry(&data, now)
    }
}

fn fresh(now: SystemTime, created: SystemTime) -> bool {
    now.duration_since(created).is_ok_and(|age| age < TTL)
}

fn key(bytes: &[u8; 16]) -> io::Result<LessSafeKey> {
    UnboundKey::new(&AES_128_GCM, bytes)
        .map(LessSafeKey::new)
        .map_err(|_| INVALID.into())
}

// Use a one-way filename. The file never stores its activation token.
fn token(data: &[u8]) -> String {
    let mut hash = Context::new(&SHA256);
    hash.update(b"Kirizen capture v1\0");
    hash.update(data);
    let id = u128::from_be_bytes(hash.finish().as_ref()[..16].try_into().unwrap());
    format!("{id:032x}")
}

fn encode(image: ImageView<'_>, now: SystemTime) -> io::Result<Vec<u8>> {
    let l = image.layout();
    if l.stride() != l.width() as usize * 4 || l.byte_len() as u64 > MAX_BYTES {
        return Err(INVALID.into());
    }
    let mut data = vec![0; 16];
    SystemRandom::new().fill(&mut data).map_err(|_| INVALID)?;
    data.extend(
        now.duration_since(UNIX_EPOCH)
            .map_err(|_| INVALID)?
            .as_secs()
            .to_le_bytes(),
    );
    data.extend(l.width().to_le_bytes());
    data.extend(l.height().to_le_bytes());
    data.push(u8::from(image.has_alpha()));
    let mut encoder = ZlibEncoder::new(data, Compression::fast());
    encoder.write_all(image.bytes())?;
    encoder.finish()
}

fn decode(data: &[u8], now: SystemTime) -> io::Result<OwnedImage> {
    let header = data.get(..HEADER).ok_or(INVALID)?;
    let timestamp = u64::from_le_bytes(header[16..24].try_into().unwrap());
    let created = UNIX_EPOCH
        .checked_add(Duration::from_secs(timestamp))
        .ok_or(INVALID)?;
    if !fresh(now, created) {
        return Err(INVALID.into());
    }
    let w = u32::from_le_bytes(header[24..28].try_into().unwrap());
    let h = u32::from_le_bytes(header[28..32].try_into().unwrap());
    let len = Layout::packed(w, h).map_err(|_| INVALID)?.byte_len();
    if len as u64 > MAX_BYTES {
        return Err(INVALID.into());
    }
    let mut pixels = Vec::new();
    pixels
        .try_reserve_exact(len + 1)
        .map_err(io::Error::other)?;
    ZlibDecoder::new(&data[HEADER..])
        .take((len + 1) as u64)
        .read_to_end(&mut pixels)?;
    match header[32] {
        0 => OwnedImage::from_packed(w, h, pixels),
        1 => OwnedImage::from_bgra(w, h, pixels),
        _ => return Err(INVALID.into()),
    }
    .map_err(|_| INVALID.into())
}

pub(crate) fn notify(image: ImageView<'_>) -> Option<()> {
    // All work here happens after the overlay closes and clipboard transfers.
    // The short-lived worker stays alive through Show, even without a listener.
    let cache = Cache::open(directory().ok()?).ok()?;
    cache.prune(SystemTime::now(), 0, false).ok()?;
    if !kirizen::config::load().ok()?.notifications {
        return None;
    }
    let publisher = super::prepare()?;
    let now = SystemTime::now();
    let data = encode(image, now).ok()?;
    submit(&cache, publisher, now, data, super::Message::Screenshot)
}

fn submit(
    cache: &Cache,
    publisher: super::Publisher,
    now: SystemTime,
    data: Vec<u8>,
    message: super::Message<'_>,
) -> Option<()> {
    let id = cache.put(data).ok()?;
    if !publisher.show(&id, now + TTL, message) {
        let _ = fs::remove_file(cache.record(&id));
        return None;
    }
    Some(())
}

pub(crate) enum Entry {
    Image(OwnedImage),
    Recording(Recording),
    Update { early: bool },
}

pub(crate) struct Recording {
    select: bool,
    path: PathBuf,
    stamp: [u8; 40],
}

// Authenticate the file identity and metadata, not just its name. A large
// recording is never copied into the notification cache or read into memory.
fn stamp(file: &File) -> Option<[u8; 40]> {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ID_INFO, FileIdInfo, GetFileInformationByHandleEx,
    };
    let meta = file.metadata().ok()?;
    if !meta.is_file()
        || meta.len() == 0
        || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    {
        return None;
    }
    let mut id = FILE_ID_INFO::default();
    // SAFETY: the live file handle and aligned output span the synchronous call.
    if unsafe {
        GetFileInformationByHandleEx(
            file.as_raw_handle(),
            FileIdInfo,
            std::ptr::from_mut(&mut id).cast(),
            size_of::<FILE_ID_INFO>() as u32,
        )
    } == 0
    {
        return None;
    }
    let mut out = [0; 40];
    out[..8].copy_from_slice(&id.VolumeSerialNumber.to_le_bytes());
    out[8..24].copy_from_slice(&id.FileId.Identifier);
    out[24..32].copy_from_slice(&meta.len().to_le_bytes());
    out[32..].copy_from_slice(&meta.last_write_time().to_le_bytes());
    Some(out)
}

const VIDEO: &[u8; 9] = b"\0\0\0\0video"; // zero width cannot be an image

const SAVED: &[u8; 9] = b"\0\0\0\0saved";
const UPDATE: &[u8; 9] = b"\0\0\0\0check";

fn decode_entry(data: &[u8], now: SystemTime) -> io::Result<Entry> {
    let select = data.get(24..33) == Some(SAVED.as_slice());
    let update = data.get(24..33) == Some(UPDATE.as_slice());
    if !select && !update && data.get(24..33) != Some(VIDEO.as_slice()) {
        return decode(data, now).map(Entry::Image);
    }
    let seconds = u64::from_le_bytes(data[16..24].try_into().unwrap());
    let created = UNIX_EPOCH
        .checked_add(Duration::from_secs(seconds))
        .ok_or(INVALID)?;
    if !fresh(now, created) {
        return Err(INVALID.into());
    }
    if update {
        return match &data[33..] {
            [early @ 0..=1] => Ok(Entry::Update { early: *early == 1 }),
            _ => Err(INVALID.into()),
        };
    }
    let stamp = data.get(33..73).ok_or(INVALID)?.try_into().unwrap();
    let path = PathBuf::from(std::str::from_utf8(&data[73..]).map_err(|_| INVALID)?);
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("mp4") || e.eq_ignore_ascii_case("gif"))
    {
        return Err(INVALID.into());
    }
    Ok(Entry::Recording(Recording {
        path,
        stamp,
        select,
    }))
}

impl Recording {
    pub(crate) fn reveal(self) -> Option<()> {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::UI::Shell::{
            ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_EXECUTABLE, AssocQueryStringW, ILCreateFromPathW,
            ILFree, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW,
            SHOpenFolderAndSelectItems, ShellExecuteExW,
        };
        let _apartment = super::Apartment::enter()?;
        let gif = self.path.extension()?.eq_ignore_ascii_case("gif");
        let _pins = kirizen::export::recording_directory(&self.path, gif).ok()?;
        let file = OpenOptions::new()
            .read(true)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&self.path)
            .ok()?;
        if stamp(&file)? != self.stamp {
            return None;
        }
        let name: Vec<u16> = self.path.as_os_str().encode_wide().chain([0]).collect();
        // SAFETY: COM is initialized and the verified local file is pinned.
        // Zero children selects this absolute item in its containing folder.
        // The returned PIDL is freed once after the synchronous shell request.
        unsafe {
            use windows_sys::core::w;
            // Do not invoke the Open With chooser on minimal Windows images.
            // No arguments, command lines or verbs come from the toast.
            let ext = if gif { w!(".gif") } else { w!(".mp4") };
            let mut viewer = [0u16; 32768];
            let mut len = viewer.len() as u32;
            if !self.select
                && AssocQueryStringW(
                    ASSOCF_INIT_IGNOREUNKNOWN,
                    ASSOCSTR_EXECUTABLE,
                    ext,
                    w!("open"),
                    viewer.as_mut_ptr(),
                    &mut len,
                ) == 0
            {
                let mut launch = SHELLEXECUTEINFOW {
                    cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
                    fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
                    lpVerb: w!("open"),
                    lpFile: name.as_ptr(),
                    nShow: windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL,
                    ..Default::default()
                };
                if ShellExecuteExW(&mut launch) != 0 {
                    return Some(());
                }
            }
            let item = ILCreateFromPathW(name.as_ptr());
            if item.is_null() {
                return None;
            }
            let hr = SHOpenFolderAndSelectItems(item, 0, std::ptr::null(), 0);
            ILFree(item);
            (hr >= 0).then_some(())
        }
    }
}

#[allow(dead_code)] // called only by the recorder companion
pub(crate) fn recording(path: &Path, file: &File, message: super::Message<'_>) -> Option<()> {
    if !kirizen::config::load().ok()?.notifications {
        return None;
    }
    let cache = Cache::open(directory().ok()?).ok()?;
    if !kirizen::config::load().ok()?.notifications {
        return None;
    }
    let publisher = super::prepare()?;
    let now = SystemTime::now();
    let mut data = vec![0; 16];
    SystemRandom::new().fill(&mut data).ok()?;
    data.extend(now.duration_since(UNIX_EPOCH).ok()?.as_secs().to_le_bytes());
    data.extend(
        if matches!(message, super::Message::Saved | super::Message::Both) {
            SAVED
        } else {
            VIDEO
        },
    );
    data.extend(stamp(file)?);
    data.extend(path.to_str()?.as_bytes());
    submit(&cache, publisher, now, data, message)
}

pub(crate) fn update(version: &str, early: bool) -> Option<()> {
    let cache = Cache::open(directory().ok()?).ok()?;
    let settings = kirizen::config::load().ok()?;
    if settings.updates == 0 || settings.early_access != early {
        return None;
    }
    let publisher = super::prepare()?;
    let now = SystemTime::now();
    let mut data = vec![0; 16];
    SystemRandom::new().fill(&mut data).ok()?;
    data.extend(now.duration_since(UNIX_EPOCH).ok()?.as_secs().to_le_bytes());
    data.extend(UPDATE);
    data.push(u8::from(early));
    submit(
        &cache,
        publisher,
        now,
        data,
        super::Message::Update(version),
    )
}

pub(crate) fn get(id: &str) -> Option<Entry> {
    Cache::open(path().ok()?)
        .ok()?
        .read(id, SystemTime::now())
        .ok()
}

pub(crate) fn forget(opt_out: bool) -> io::Result<()> {
    let root = path()?;
    if !root.try_exists()? {
        if opt_out {
            return Ok(());
        }
        return super::unregister().then_some(()).ok_or(INVALID.into());
    }
    let cache = Cache::open(root)?;
    if opt_out && !kirizen::config::load().is_ok_and(|s| !s.notifications) {
        return Ok(());
    }
    cache.prune(SystemTime::now(), 0, true)?;
    super::unregister().then_some(()).ok_or(INVALID.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn update_activation_accepts_only_an_unexpired_channel() {
        let mut data = vec![0; 24];
        data.extend(UPDATE);
        data.push(1);
        assert!(matches!(
            decode_entry(&data, UNIX_EPOCH),
            Ok(Entry::Update { early: true })
        ));
        assert!(decode_entry(&data, UNIX_EPOCH + TTL).is_err());
        data[33] = 2;
        assert!(decode_entry(&data, UNIX_EPOCH).is_err());
        data[33] = 0;
        data.extend(b"--install");
        assert!(decode_entry(&data, UNIX_EPOCH).is_err());
    }
    #[test]
    fn recording_rejects_replaced_media_wrong_types_and_expired_records() {
        let now = SystemTime::now();
        let mut data = vec![0; 16];
        SystemRandom::new().fill(&mut data).unwrap();
        let path = std::env::temp_dir().join(format!("Kirizen-{}.gif", token(&data)));
        File::create_new(&path).unwrap().write_all(b"old").unwrap();
        data.extend(
            now.duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs()
                .to_le_bytes(),
        );
        data.extend(VIDEO);
        data.extend(stamp(&File::open(&path).unwrap()).unwrap());
        data.extend(path.to_str().unwrap().as_bytes());
        assert!(decode_entry(&data, now + TTL).is_err());
        let Entry::Recording(record) = decode_entry(&data, now).unwrap() else {
            panic!()
        };
        assert_eq!(record.path, path);
        fs::remove_file(&path).unwrap();
        File::create_new(&path).unwrap().write_all(b"new").unwrap();
        assert_ne!(stamp(&File::open(&path).unwrap()).unwrap(), record.stamp);
        fs::remove_file(path).unwrap();
        data.extend(b".exe");
        assert!(decode_entry(&data, now).is_err());
    }

    #[test]
    fn exact_document_expiration_and_bounded_cleanup() {
        let now = SystemTime::now();
        let a = OwnedImage::from_bgra(1, 1, vec![4, 5, 6, 7]).unwrap();
        let b = OwnedImage::from_packed(1, 1, vec![5, 7, 9, 0]).unwrap();
        let data = encode(a.view(), now).unwrap();
        let root = std::env::temp_dir().join(format!("Kirizen-{}", token(&data)));
        fs::create_dir(&root).unwrap();
        let cache = Cache::open(root.clone()).unwrap();
        let saved = root.join("user.png");
        fs::write(&saved, b"preserve").unwrap();
        let id = cache.put(data.clone()).unwrap();
        let other = encode(b.view(), now).unwrap();
        let second = cache.put(other).unwrap();
        let read = |id: &str| match cache.read(id, SystemTime::now())? {
            Entry::Image(img) => Ok(img),
            _ => Err(io::Error::from(INVALID)),
        };
        let img = read(&id).unwrap();
        assert!(img.has_alpha());
        assert_eq!(img.view().bytes(), a.view().bytes());
        assert_eq!(read(&second).unwrap().view().bytes(), b.view().bytes());
        assert!(read("../user.png").is_err());
        assert!(decode(&data, now + TTL).is_err());
        fs::copy(cache.record(&second), cache.record(&id)).unwrap();
        assert!(read(&id).is_err());
        for _ in 0..MAX_COUNT {
            cache.put(encode(a.view(), now).unwrap()).unwrap();
        }
        assert_eq!(fs::read_dir(&root).unwrap().count(), MAX_COUNT + 2);
        cache.prune(SystemTime::now(), MAX_BYTES, false).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        cache.put(data).unwrap();
        cache.prune(SystemTime::now() + TTL, 0, false).unwrap();
        assert_eq!(fs::read(&saved).unwrap(), b"preserve");
        assert_eq!(fs::read_dir(&root).unwrap().count(), 2);
        drop(cache);
        fs::remove_file(saved).unwrap();
        fs::remove_file(root.join("lock")).unwrap();
        fs::remove_dir(root).unwrap();
    }
}
