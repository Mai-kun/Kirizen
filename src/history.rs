//! Private, opt-in local PNG history. Only one operation holds the marker
//! handle at a time. No background scanner or independent thumbnail cache.
//! The trusted settings directory supplies ACLs. Portable installations must
//! be private. A same-user process with write access can tamper with files.
use kirizen::{
    config::{self, Settings},
    export,
    image::{ImageView, OwnedImage},
    input,
};
use std::{
    fs::{self, File, OpenOptions},
    io::{ErrorKind, Read, Write},
    os::windows::{
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    time::{Duration, UNIX_EPOCH},
};
use windows_sys::Win32::{
    Foundation::SYSTEMTIME, Storage::FileSystem::*, System::SystemInformation::GetSystemTime,
};

const CAP: u64 = 512 << 20;
const AGE: Duration = Duration::from_secs(30 * 86400);
const MAX_SCAN: usize = 512;
const UNSAFE: u32 = FILE_ATTRIBUTE_REPARSE_POINT
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_RECALL_ON_OPEN
    | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;

#[derive(Clone)]
pub struct Entry {
    pub label: String,
    name: String,
    size: u64,
    dimensions: (u32, u32),
    id: [u32; 3],
    age: Duration,
}

impl Entry {
    pub fn same_record(&self, other: &Self) -> bool {
        self.name == other.name && self.id == other.id
    }
}

struct Store {
    path: PathBuf,
    prefix: String,
    _lock: File,
    _pins: Vec<File>,
}

// Require a regular single-link file. Refuse to read or delete via aliases.
fn identity(f: &File) -> Result<[u32; 3], ()> {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: f remains open and the writable output lives through the call.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut i) } == 0
        || i.dwFileAttributes & (UNSAFE | FILE_ATTRIBUTE_DIRECTORY) != 0
        || i.nNumberOfLinks != 1
    {
        return Err(());
    }
    Ok([i.dwVolumeSerialNumber, i.nFileIndexHigh, i.nFileIndexLow])
}

fn leaf(path: &Path, deleting: bool) -> Result<File, ()> {
    OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | if deleting { DELETE } else { 0 })
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
        .open(path)
        .map_err(|_| ())
}

fn unlink(file: File, id: [u32; 3]) -> Result<(), ()> {
    if identity(&file)? != id {
        return Err(());
    }
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: dispose only the checked DELETE-capable, live handle. The
    // synchronous call borrows a fully initialized FILE_DISPOSITION_INFO.
    let ok = unsafe {
        SetFileInformationByHandle(
            file.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            size_of_val(&info) as u32,
        )
    };
    (ok != 0).then_some(()).ok_or(())
}

fn clock() -> Result<u128, ()> {
    Ok(UNIX_EPOCH.elapsed().map_err(|_| ())?.as_nanos())
}

impl Store {
    fn open(base: &Path, create: bool) -> Result<Option<Self>, ()> {
        // config::path already excludes network drives. Pin all existing
        // ancestors against replacement before creating or listing anything.
        let path = base.join("Kirizen-History-v1");
        let mut current = PathBuf::new();
        let mut pins = Vec::new();
        let mut fresh = false;
        for component in path.components() {
            current.push(component);
            if !current.is_absolute() {
                continue;
            }
            if current == path && create {
                match fs::create_dir(&path) {
                    Ok(()) => fresh = true,
                    Err(e) if e.kind() == ErrorKind::AlreadyExists => {}
                    Err(_) => return Err(()),
                }
            }
            let pin = match OpenOptions::new()
                .access_mode(FILE_READ_ATTRIBUTES)
                .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
                .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
                .open(&current)
            {
                Ok(f) => f,
                Err(e) if !create && e.kind() == ErrorKind::NotFound => return Ok(None),
                Err(_) => return Err(()),
            };
            let m = pin.metadata().map_err(|_| ())?;
            if !m.is_dir() || m.file_attributes() & UNSAFE != 0 {
                return Err(());
            }
            pins.push(pin);
        }
        // Never adopt an existing unmarked directory. The namespace token
        // avoids mistaking ordinary user PNGs for records. It is not secret.
        let mut lock = OpenOptions::new()
            .read(true)
            .write(fresh)
            .create_new(fresh)
            .share_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL)
            .open(path.join("kirizen-v1.lock"))
            .map_err(|_| ())?;
        identity(&lock)?;
        let token = if fresh {
            let token = format!("{:032x}", clock()?);
            lock.write_all(token.as_bytes()).map_err(|_| ())?;
            lock.sync_all().map_err(|_| ())?;
            token
        } else {
            let mut token = String::new();
            (&mut lock)
                .take(33)
                .read_to_string(&mut token)
                .map_err(|_| ())?;
            if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(());
            }
            token
        };
        Ok(Some(Self {
            path,
            prefix: format!("kz-{token}-"),
            _lock: lock,
            _pins: pins,
        }))
    }

    fn entry(&self, name: String) -> Result<Option<Entry>, ()> {
        let Some(s) = name
            .strip_prefix(&self.prefix)
            .and_then(|n| n.strip_suffix(".png"))
        else {
            return Ok(None);
        };
        // YYYYMMDD-HHMMSS-<20 digit nanoseconds>-WWWWWxHHHHH
        if s.len() != 48
            || !s.is_ascii()
            || !s.bytes().enumerate().all(|(i, b)| match i {
                8 | 15 | 36 => b == b'-',
                42 => b == b'x',
                _ => b.is_ascii_digit(),
            })
        {
            return Ok(None);
        }
        let width = s[37..42].parse().map_err(|_| ())?;
        let height = s[43..48].parse().map_err(|_| ())?;
        let label = format!(
            "{}-{}-{}   {}:{}:{} UTC    {width} × {height}",
            &s[..4],
            &s[4..6],
            &s[6..8],
            &s[9..11],
            &s[11..13],
            &s[13..15]
        );
        let age = UNIX_EPOCH
            .elapsed()
            .map_err(|_| ())?
            .saturating_sub(Duration::from_nanos(s[16..36].parse().map_err(|_| ())?));
        let file = leaf(&self.path.join(&name), false)?;
        let id = identity(&file)?;
        let size = file.metadata().map_err(|_| ())?.len();
        Ok(Some(Entry {
            label,
            name,
            size,
            dimensions: (width, height),
            id,
            age,
        }))
    }

    fn scan(&self) -> Result<Vec<Entry>, ()> {
        let mut records = Vec::new();
        for (i, item) in fs::read_dir(&self.path).map_err(|_| ())?.enumerate() {
            if i >= MAX_SCAN {
                return Err(());
            }
            let Ok(name) = item.map_err(|_| ())?.file_name().into_string() else {
                continue;
            };
            if let Some(record) = self.entry(name)? {
                records.push(record);
            }
        }
        records.sort_unstable_by(|a, b| b.name.cmp(&a.name));
        Ok(records)
    }

    fn remove(&self, entry: &Entry) -> Result<(), ()> {
        if !entry.name.starts_with(&self.prefix) {
            return Err(());
        }
        unlink(leaf(&self.path.join(&entry.name), true)?, entry.id)
    }

    fn image(&self, entry: &Entry) -> Result<OwnedImage, ()> {
        if !entry.name.starts_with(&self.prefix) {
            return Err(());
        }
        let path = self.path.join(&entry.name);
        let pin = leaf(&path, false)?;
        if identity(&pin)? != entry.id {
            return Err(());
        }
        let image = input::open(&path).map_err(|_| ())?;
        let l = image.view().layout();
        if (l.width(), l.height()) != entry.dimensions {
            return Err(());
        }
        Ok(image)
    }

    fn prune(&self, limit: usize) -> Result<Vec<Entry>, ()> {
        let mut bytes = 0u64;
        let mut kept = Vec::new();
        for item in self.scan()? {
            if kept.len() >= limit || item.age >= AGE || item.size > CAP - bytes {
                self.remove(&item)?;
            } else {
                bytes += item.size;
                kept.push(item);
            }
        }
        Ok(kept)
    }

    fn save(&self, image: ImageView<'_>, limit: usize) -> Result<(), ()> {
        let l = image.layout();
        if !(1..=200).contains(&limit)
            || l.byte_len() > 64 << 20
            || l.width().max(l.height()) > 16384
        {
            return Err(());
        }
        self.prune(limit)?;
        let mut dt = SYSTEMTIME::default();
        // SAFETY: writable local storage, synchronous UTC read.
        unsafe { GetSystemTime(&mut dt) };
        let name = format!(
            "{}{:04}{:02}{:02}-{:02}{:02}{:02}-{:020}-{:05}x{:05}.png",
            self.prefix,
            dt.wYear,
            dt.wMonth,
            dt.wDay,
            dt.wHour,
            dt.wMinute,
            dt.wSecond,
            clock()?,
            l.width(),
            l.height()
        );
        export::save_png(image, &self.path.join(&name)).map_err(|_| ())?;
        // Never discard an older image to make room before the new image
        // actually exists. One extra publication can overlap the steady cap.
        self.prune(limit)?
            .iter()
            .any(|e| e.name == name)
            .then_some(())
            .ok_or(())
    }
}

fn store(create: bool) -> Result<Option<Store>, ()> {
    let settings = config::path().map_err(|_| ())?;
    Store::open(settings.parent().ok_or(())?, create)
}

pub fn record(image: ImageView<'_>, settings: &Settings) -> Result<(), ()> {
    if !settings.history {
        return Ok(());
    }
    // An editor or countdown may have outlived the user's consent.
    let latest = config::load().map_err(|_| ())?;
    if !latest.history {
        return Ok(());
    }
    store(true)?
        .ok_or(())?
        .save(image, usize::from(latest.history_limit))
}

pub fn list() -> Result<Vec<Entry>, ()> {
    let Some(s) = store(false)? else {
        return Ok(Vec::new());
    };
    let settings = config::load().map_err(|_| ())?;
    if settings.history {
        s.prune(usize::from(settings.history_limit))
    } else {
        s.scan()
    }
}

pub fn load(e: &Entry) -> Result<OwnedImage, ()> {
    store(false)?.ok_or(())?.image(e)
}
pub fn delete(e: &Entry) -> Result<(), ()> {
    store(false)?.ok_or(())?.remove(e)
}
pub fn clear() -> Result<(), ()> {
    if let Some(s) = store(false)? {
        s.prune(0)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_history() {
        let root = std::env::temp_dir().join(format!("kz-history-test-{}", clock().unwrap()));
        fs::create_dir(&root).unwrap();
        let image = OwnedImage::from_packed(2, 1, vec![2, 3, 5, 0, 9, 10, 11, 0]).unwrap();
        record(image.view(), &Settings::default()).unwrap();
        assert!(Store::open(&root, false).unwrap().is_none());
        {
            let s = Store::open(&root, true).unwrap().unwrap();
            assert!(Store::open(&root, true).is_err());
            let unrelated = s.path.join("ordinary.png");
            fs::write(&unrelated, b"unchanged").unwrap();
            let partial = s.path.join(".kirizen-8888888-1.tmp");
            fs::write(&partial, b"interrupted").unwrap();
            s.save(image.view(), 1).unwrap();
            let e = s.scan().unwrap().remove(0);
            assert!(s.scan().unwrap()[0].same_record(&e));
            let fetched = s.image(&e).unwrap();
            assert_eq!(fetched.view().bytes()[..3], [2, 3, 5]);
            assert!(e.label.contains("2 × 1"));
            fs::write(s.path.join(&e.name), b"broken").unwrap();
            assert!(s.image(&e).is_err());
            std::thread::sleep(Duration::from_millis(2));
            s.save(image.view(), 1).unwrap();
            assert!(s.image(&e).is_err());
            assert_eq!(s.scan().unwrap().len(), 1);
            assert!(!s.scan().unwrap()[0].same_record(&e));
            s.prune(0).unwrap();
            assert!(s.scan().unwrap().is_empty());
            assert_eq!(fs::read(unrelated).unwrap(), b"unchanged");
            assert!(partial.exists());
        }
        fs::remove_dir_all(root).unwrap();
    }
}
