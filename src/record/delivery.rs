//! Immediate Windows file paste. Only a successful temporary copy gets a
//! cleanup receipt. Never sweep a saved, replaced, incomplete or failed copy.
use crate::file::{self, Recovery};
use kirizen::{clipboard, export, locale::tr};
use ring::{
    digest::{Context, SHA256, digest},
    rand::{SecureRandom, SystemRandom},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStrExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::AsRawHandle,
    },
    path::{Path, PathBuf},
    ptr::null_mut,
    time::{Duration, SystemTime},
};
use windows_sys::{
    Win32::{
        Foundation::GENERIC_READ,
        Storage::FileSystem::*,
        System::DataExchange::{
            CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
            RegisterClipboardFormatW,
        },
        UI::Shell::DragQueryFileW,
    },
    core::w,
};

const CAP: u64 = 64 << 30;
const MIN_FREE: u64 = 256 << 20;
const FILES: usize = 32;
const TTL: Duration = Duration::from_secs(24 * 3600);
const GRACE: Duration = Duration::from_secs(15 * 60);
const FLAGS: u32 = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;

fn regular(f: &File) -> io::Result<()> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    let forbidden = FILE_ATTRIBUTE_DIRECTORY
        | FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    // SAFETY: the live file handle and writable output outlive the query.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & forbidden != 0
        || info.nNumberOfLinks != 1
    {
        return Err(INVALID.into());
    }
    Ok(())
}

/// Keep all ancestors and the actual renamed file stable through hand-off.
pub fn pin(path: &Path, recovery: &Recovery) -> Result<(Vec<File>, File), String> {
    let changed = || {
        tr((
            "The completed recording is unavailable or has changed.",
            "Готовая запись недоступна или была изменена.",
        ))
        .to_owned()
    };
    let gif = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("gif"));
    let pins = export::recording_directory(path, gif).map_err(|_| changed())?;
    let f = OpenOptions::new()
        .access_mode(GENERIC_READ)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FLAGS)
        .open(path)
        .map_err(|_| changed())?;
    if regular(&f).is_err()
        || !recovery.matches(&f)
        || f.metadata().map_err(|_| changed())?.len() == 0
    {
        return Err(changed());
    }
    Ok((pins, f))
}

pub fn copy(path: &Path, _pinned: &File) -> Result<(), String> {
    // The existing one-shot clipboard session creates its own message-only
    // owner, even if the recording panel has been hidden or destroyed.
    let recover = tr((
        "Couldn't confirm clipboard delivery. Open the folder below and copy the recording in Explorer.",
        "Не удалось подтвердить копирование. Откройте папку по пути ниже и скопируйте запись в Проводнике.",
    ));
    clipboard::publish_recording(path).map_err(|e| format!("{recover} ({e:?})"))?;
    // The message-only owner is gone. Check what the shell can read while
    // the final file is still pinned. Never overwrite an intervening copy.
    let guard = Clipboard::acquire(true).ok_or(recover)?;
    if guard.path().flatten().as_deref() != Some(path) {
        return Err(recover.to_owned());
    }
    Ok(())
}

fn root() -> io::Result<PathBuf> {
    let exe = std::env::current_exe()?.canonicalize()?;
    let hash = digest(&SHA256, exe.to_str().ok_or(INVALID)?.as_bytes());
    let id = u128::from_be_bytes(hash.as_ref()[..16].try_into().unwrap());
    Ok(
        PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or(INVALID)?)
            .join("Kirizen")
            .join("RecordingClipboard")
            .join(format!("{id:032x}")),
    )
}

fn name(gif: bool) -> io::Result<String> {
    let mut bytes = [0; 16];
    SystemRandom::new().fill(&mut bytes).map_err(|_| INVALID)?;
    let ext = if gif { "gif" } else { "mp4" };
    Ok(format!("Kirizen-{:032x}.{ext}", u128::from_be_bytes(bytes)))
}

fn generated(name: &str) -> bool {
    name.strip_prefix("Kirizen-")
        .and_then(|s| s.split_once('.'))
        .is_some_and(|(id, ext)| {
            matches!(ext, "mp4" | "gif")
                && id.len() == 32
                && id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        })
}

fn parents(path: &Path) -> io::Result<Vec<File>> {
    export::pin_local_parent(path).map_err(|_| INVALID.into())
}

fn available(dir: &Path) -> io::Result<u64> {
    let folder: Vec<_> = dir.as_os_str().encode_wide().chain([0]).collect();
    let mut free = 0;
    // SAFETY: pinned local path, terminated input and live writable result.
    if unsafe { GetDiskFreeSpaceExW(folder.as_ptr(), &mut free, null_mut(), null_mut()) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(free)
}

fn allocate(gif: bool) -> io::Result<PathBuf> {
    let dir = root()?;
    for folder in dir
        .ancestors()
        .take(3)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
    {
        let _pins = parents(folder)?;
        match fs::create_dir(folder) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    let path = dir.join(name(gif)?);
    let _pins = parents(&path)?;
    // The recorder singleton admits one active writer. Budget its maximum
    // size before capture, without allocating a multi-gigabyte file.
    sweep(
        &dir,
        SystemTime::now(),
        file::size_limit(gif),
        false,
        Clipboard::open,
    )?;
    if available(&dir)? < MIN_FREE || path.try_exists()? {
        return Err(INVALID.into());
    }
    Ok(path)
}

pub fn temporary(gif: bool) -> Result<PathBuf, String> {
    let path = allocate(gif).map_err(|_| tr((
        "Temporary recording storage is full or unavailable. Choose a permanent destination or free space.",
        "Временная папка для записи заполнена или недоступна. Выберите папку для сохранения или освободите место.",
    )).to_owned())?;
    file::Stage::new(&path, gif)?.check()?;
    Ok(path)
}

// The receipt binds a regular, single-link file to the actual volume, file
// ID, creation time, original size and write time. It contains no paths and
// never causes an arbitrary path to be opened. The profile ACL is trusted.
fn stamp(f: &File, name: &str, media: Option<&[u8]>) -> io::Result<[u8; 32]> {
    regular(f)?;
    let (volume, id) = file::identity(f).map_err(|_| INVALID)?;
    let meta = f.metadata()?;
    let mut ctx = Context::new(&SHA256);
    ctx.update(b"Kirizen recording receipt v1\0");
    ctx.update(name.as_bytes());
    ctx.update(&volume.to_le_bytes());
    ctx.update(&id);
    ctx.update(&meta.creation_time().to_le_bytes());
    if let Some(media) = media {
        ctx.update(media);
    } else {
        ctx.update(&meta.len().to_le_bytes());
        ctx.update(&meta.last_write_time().to_le_bytes());
    }
    Ok(ctx.finish().as_ref().try_into().unwrap())
}

fn record(dir: &Path, path: &Path, media: &File) -> io::Result<()> {
    let name = path.file_name().and_then(|n| n.to_str()).ok_or(INVALID)?;
    if !generated(name) || path.parent() != Some(dir) {
        return Err(INVALID.into());
    }
    let tag = stamp(media, name, None)?;
    let mut receipt = File::options()
        .read(true)
        .write(true)
        .create_new(true)
        .share_mode(0)
        .custom_flags(FLAGS)
        .open(dir.join(format!("{name}.receipt")))?;
    let seal = stamp(&receipt, name, Some(&tag))?;
    receipt.write_all(&tag)?;
    receipt.write_all(&seal)?;
    receipt.sync_all()
}

pub fn completed(path: &Path, temporary: bool, copied: bool, media: &File) -> Result<(), String> {
    if !temporary || !copied {
        // The user must be able to recover failed deliveries by hand.
        return Ok(());
    }
    root().and_then(|dir| record(&dir, path, media)).map_err(|_| tr((
        "Automatic cleanup is unavailable. Manage this temporary file manually.",
        "Автоматическая очистка недоступна. Удалите временный файл вручную, когда он больше не нужен.",
    )).to_owned())
}

// A read-only lease held only while checking and retiring eligible entries.
// No clipboard data is changed. Defer cleanup when a file list is busy,
// external, ambiguous, or cannot be read safely.
struct Clipboard;
impl Drop for Clipboard {
    fn drop(&mut self) {
        // SAFETY: one successful open on this same synchronous thread.
        unsafe { CloseClipboard() };
    }
}

impl Clipboard {
    fn acquire(retry: bool) -> Option<Self> {
        let mut delays = [5, 10, 20, 40, 80, 100, 100].into_iter();
        // SAFETY: null owner for a read-only lease. Drop closes it on this thread.
        while unsafe { OpenClipboard(null_mut()) } == 0 {
            if !retry {
                return None;
            }
            std::thread::sleep(Duration::from_millis(delays.next()?));
        }
        Some(Self)
    }

    fn open(dir: &Path) -> Option<(Self, Option<String>)> {
        let guard = Self::acquire(false)?;
        let Some(path) = guard.path()? else {
            return Some((guard, None));
        };
        let name = path.file_name()?.to_str()?;
        if path.parent() != Some(dir) || !generated(name) {
            return None;
        }
        Some((guard, Some(name.to_owned())))
    }

    // None means unreadable or ambiguous. Some(None) means no file list.
    fn path(&self) -> Option<Option<PathBuf>> {
        const CF_HDROP: u32 = 15;
        // SAFETY: read-only open with no owner. The guard keeps all borrowed
        // clipboard handles valid until the last shell call and deletion.
        unsafe {
            if IsClipboardFormatAvailable(CF_HDROP) == 0 {
                return Some(None);
            }
            let private =
                RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
            if private == 0 || IsClipboardFormatAvailable(private) == 0 {
                return None;
            }
            let drop = GetClipboardData(CF_HDROP);
            if drop.is_null() || DragQueryFileW(drop, u32::MAX, null_mut(), 0) != 1 {
                return None;
            }
            let len = DragQueryFileW(drop, 0, null_mut(), 0);
            if !(1..=32767).contains(&len) {
                return None;
            }
            let mut path = vec![0u16; len as usize + 1];
            if DragQueryFileW(drop, 0, path.as_mut_ptr(), len + 1) != len {
                return None;
            }
            let path = PathBuf::from(String::from_utf16(&path[..len as usize]).ok()?);
            Some(Some(path))
        }
    }
}

fn unlink(f: &File) -> io::Result<()> {
    let info = FILE_DISPOSITION_INFO { DeleteFile: true };
    // SAFETY: the exclusive DELETE-capable handle still refers to the same
    // checked object. The kernel consumes this local structure synchronously.
    if unsafe {
        SetFileInformationByHandle(
            f.as_raw_handle(),
            FileDispositionInfo,
            std::ptr::from_ref(&info).cast(),
            size_of_val(&info) as u32,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn remove(dir: &Path, name: &str) -> io::Result<()> {
    let mut receipt = OpenOptions::new()
        .access_mode(GENERIC_READ | DELETE)
        .share_mode(0)
        .custom_flags(FLAGS)
        .open(dir.join(format!("{name}.receipt")))?;
    regular(&receipt)?;
    if receipt.metadata()?.len() != 64 {
        return Err(INVALID.into());
    }
    let mut data = [0; 64];
    receipt.read_exact(&mut data)?;
    let (tag, seal) = data.split_at(32);
    if stamp(&receipt, name, Some(tag))? != seal {
        return Err(INVALID.into());
    }
    match OpenOptions::new()
        .access_mode(FILE_READ_ATTRIBUTES | DELETE)
        .share_mode(0)
        .custom_flags(FLAGS)
        .open(dir.join(name))
    {
        Ok(media) => {
            if stamp(&media, name, None)? != tag {
                return Err(INVALID.into());
            }
            unlink(&media)?;
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => (),
        Err(e) => return Err(e),
    }
    unlink(&receipt)
}

struct Inventory {
    bytes: u64,
    count: usize,
    receipts: Vec<(SystemTime, String)>,
}

fn inventory(dir: &Path) -> io::Result<Inventory> {
    let mut bytes = 0u64;
    let mut count = 0;
    let mut receipts = Vec::new();
    for (index, entry) in fs::read_dir(dir)?.enumerate() {
        if index >= 256 {
            return Err(INVALID.into());
        }
        let entry = entry?;
        let meta = entry.metadata()?;
        if !meta.is_file() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
            continue;
        }
        let leaf = entry.file_name();
        let Some(name) = leaf.to_str() else { continue };
        if let Some(base) = name.strip_suffix(".receipt").filter(|s| generated(s)) {
            receipts.push((meta.modified()?, base.to_owned()));
        } else if name.ends_with(".mp4") || name.ends_with(".gif") {
            // Count failed copies and incomplete media too, without claiming
            // ownership or trying to reclaim them.
            count += 1;
            bytes = bytes.checked_add(meta.len()).ok_or(INVALID)?;
        }
    }
    Ok(Inventory {
        bytes,
        count,
        receipts,
    })
}

pub fn usage() -> io::Result<(PathBuf, usize, u64)> {
    let dir = root()?;
    if !dir.try_exists()? {
        return Ok((dir, 0, 0));
    }
    let _pins = parents(&dir.join("receipt"))?;
    let files = inventory(&dir)?;
    Ok((dir, files.count, files.bytes))
}

fn sweep<G>(
    dir: &Path,
    now: SystemTime,
    reserve: u64,
    clear: bool,
    open: impl FnOnce(&Path) -> Option<(G, Option<String>)>,
) -> io::Result<()> {
    sweep_with_space(dir, now, reserve, clear, open, available)
}

fn sweep_with_space<G>(
    dir: &Path,
    now: SystemTime,
    reserve: u64,
    clear: bool,
    open: impl FnOnce(&Path) -> Option<(G, Option<String>)>,
    mut space: impl FnMut(&Path) -> io::Result<u64>,
) -> io::Result<()> {
    let Inventory {
        mut bytes,
        mut count,
        mut receipts,
    } = inventory(dir)?;
    bytes = bytes.checked_add(reserve).ok_or(INVALID)?;
    count += usize::from(reserve > 0);
    let mut low = reserve > 0 && space(dir)? < MIN_FREE;
    receipts.sort_unstable();
    if receipts.first().is_some_and(|(oldest, _)| {
        clear
            || now.duration_since(*oldest).unwrap_or_default() >= TTL
            || low
            || bytes > CAP
            || count > FILES
    }) && let Some((_lease, active)) = open(dir)
    {
        for (written, name) in receipts {
            let age = now.duration_since(written).unwrap_or_default();
            if !clear && (age < GRACE || (age < TTL && !low && bytes <= CAP && count <= FILES)) {
                break;
            }
            if active.as_ref() == Some(&name) {
                continue;
            }
            let size = dir.join(&name).symlink_metadata().ok().map(|m| m.len());
            if remove(dir, &name).is_ok()
                && let Some(len) = size
            {
                bytes = bytes.saturating_sub(len);
                count = count.saturating_sub(1);
                // Logical media length overstates reclaimed bytes for sparse
                // or compressed files. Recheck before retiring another file.
                if low {
                    low = space(dir)? < MIN_FREE;
                }
            }
        }
    }
    if low || bytes > CAP || count > FILES || (clear && count > 0) {
        return Err(INVALID.into());
    }
    Ok(())
}

fn prune(clear: bool) -> io::Result<()> {
    let dir = root()?;
    if !dir.try_exists()? {
        return Ok(());
    }
    let _pins = parents(&dir.join("receipt"))?;
    sweep(&dir, SystemTime::now(), 0, clear, Clipboard::open)
}

pub fn cleanup() {
    let _ = prune(false);
}

pub fn uninstall() -> bool {
    prune(true).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(test: impl FnOnce(&Path)) {
        let dir = std::env::temp_dir().join(name(false).unwrap());
        fs::create_dir(&dir).unwrap();
        let _pins = parents(&dir.join("fixture")).unwrap();
        test(&dir);
        drop(_pins);
        fs::remove_dir(&dir).unwrap();
    }

    fn clip(dir: &Path, gif: bool) -> PathBuf {
        let path = dir.join(name(gif).unwrap());
        let mut f = File::create_new(&path).unwrap();
        f.write_all(b"fixture").unwrap();
        drop(f);
        record(dir, &path, &File::open(&path).unwrap()).unwrap();
        path
    }

    fn no_files(_: &Path) -> Option<((), Option<String>)> {
        Some(((), None))
    }

    #[test]
    fn only_a_published_unchanged_file_can_be_pinned() {
        fixture(|dir| {
            let path = dir.join("done.mp4");
            let stage = file::Stage::new(&path, false).unwrap();
            let recovery = Recovery::default();
            let mut original = File::create_new(stage.path()).unwrap();
            original.write_all(b"clip").unwrap();
            recovery.created(stage.path(), &original);
            drop(original);
            assert!(pin(&path, &recovery).is_err());
            fs::rename(stage.path(), &path).unwrap();
            let guard = pin(&path, &recovery).unwrap();
            assert!(fs::rename(&path, stage.path()).is_err());
            drop(guard);
            fs::rename(&path, stage.path()).unwrap();
            fs::write(&path, b"replaced").unwrap();
            assert!(pin(&path, &recovery).is_err());
            fs::remove_file(path).unwrap();
            fs::remove_file(stage.path()).unwrap();
        });
    }

    #[test]
    fn expiry_and_uninstall_protect_active_busy_and_undelivered_files() {
        fixture(|dir| {
            let mp4 = clip(dir, false);
            let gif = clip(dir, true);
            let saved = dir.join(name(false).unwrap());
            let failed = dir.join(name(true).unwrap());
            let partial = dir.join("Kirizen-123.incomplete.mp4");
            for path in [&saved, &failed, &partial] {
                fs::write(path, b"keep").unwrap();
            }
            completed(&saved, false, true, &File::open(&saved).unwrap()).unwrap();
            completed(&failed, true, false, &File::open(&failed).unwrap()).unwrap();
            let now = SystemTime::now();
            sweep(dir, now, 0, false, |_| -> Option<((), Option<String>)> {
                panic!("fresh files")
            })
            .unwrap();
            let later = now + TTL + Duration::from_secs(2);
            sweep(dir, later, 0, false, |_| None::<((), Option<String>)>).unwrap();
            let pinned = File::open(&gif).unwrap();
            let active = |_: &Path| {
                Some((
                    (),
                    Some(mp4.file_name().unwrap().to_str().unwrap().to_owned()),
                ))
            };
            sweep(dir, later, 0, false, active).unwrap();
            assert!(mp4.is_file() && gif.is_file());
            drop(pinned);
            sweep(dir, later, 0, false, active).unwrap();
            assert!(mp4.is_file() && !gif.exists());
            assert!(sweep(dir, now, 0, true, active).is_err());
            assert!(mp4.is_file());
            assert!(sweep(dir, now, 0, true, no_files).is_err());
            assert!(!mp4.exists());
            for path in [saved, failed, partial] {
                assert_eq!(fs::read(&path).unwrap(), b"keep");
                fs::remove_file(path).unwrap();
            }
        });
    }

    #[test]
    fn low_space_respects_grace_and_stops_when_free_space_recovers() {
        fixture(|dir| {
            let first = clip(dir, false);
            let second = clip(dir, true);
            let now = SystemTime::now();
            let files = inventory(dir).unwrap();
            assert_eq!((files.count, files.bytes), (2, 14));
            let reserve = file::size_limit(true);
            assert!(
                sweep_with_space(dir, now, reserve, false, no_files, |_| Ok(MIN_FREE - 1)).is_err()
            );
            assert!(first.exists() && second.exists());
            let later = now + GRACE + Duration::from_secs(2);
            let mut free = [MIN_FREE - 1, MIN_FREE].into_iter();
            sweep_with_space(dir, later, reserve, false, no_files, |_| {
                Ok(free.next().unwrap())
            })
            .unwrap();
            assert_ne!(first.exists(), second.exists());
            sweep(dir, now, 0, true, no_files).unwrap();
        });
    }

    #[test]
    fn pressure_preserves_grace_and_caps_future_allocations() {
        fixture(|dir| {
            let path = clip(dir, false);
            let now = SystemTime::now();
            assert!(sweep(dir, now, CAP, false, no_files).is_err());
            assert!(path.exists());
            let later = now + GRACE + Duration::from_secs(1);
            sweep(dir, later, CAP, false, no_files).unwrap();
            assert!(!path.exists());
            let mut paths = Vec::new();
            for _ in 0..FILES {
                paths.push(clip(dir, true));
            }
            assert!(
                sweep(
                    dir,
                    SystemTime::now(),
                    file::size_limit(true),
                    false,
                    no_files
                )
                .is_err()
            );
            sweep(
                dir,
                SystemTime::now() + GRACE + Duration::from_secs(1),
                file::size_limit(true),
                false,
                no_files,
            )
            .unwrap();
            assert_eq!(paths.iter().filter(|p| p.exists()).count(), FILES - 1);
            sweep(dir, now, 0, true, no_files).unwrap();
        });
    }

    #[test]
    fn replacements_edits_and_hardlinks_are_never_swept() {
        fixture(|dir| {
            let replaced = clip(dir, false);
            let original = dir.join("saved.mp4");
            fs::rename(&replaced, &original).unwrap();
            fs::write(&replaced, b"fixture").unwrap();
            let changed = clip(dir, true);
            fs::write(&changed, b"user-saved animation").unwrap();
            let linked = clip(dir, false);
            let alias = dir.join("another.mp4");
            fs::hard_link(&linked, &alias).unwrap();
            assert!(sweep(dir, SystemTime::now(), 0, true, no_files).is_err());
            for path in [replaced, original, changed, linked, alias] {
                assert!(path.exists());
                fs::remove_file(path).unwrap();
            }
            sweep(dir, SystemTime::now(), 0, true, no_files).unwrap();
        });
    }
}
