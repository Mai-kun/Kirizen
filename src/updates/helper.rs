//! A one-shot Settings copy runs outside the files being replaced. The
//! installation directory is trusted and the launching Settings holds its lease
//! until handoff. No external path, URL or consent flag is accepted on argv.
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
};
use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::{
        ffi::OsStringExt,
        fs::{MetadataExt, OpenOptionsExt},
        io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, DELETE, FILE_ATTRIBUTE_REPARSE_POINT,
        FILE_DISPOSITION_FLAG_DELETE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO,
        FILE_DISPOSITION_INFO_EX, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
        FILE_SHARE_DELETE, FILE_SHARE_READ, FileDispositionInfo, FileDispositionInfoEx,
        GetFileInformationByHandle, SetFileInformationByHandle,
    },
    System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    },
};

const SETTINGS: &str = "kirizen-settings.exe";
const FLAG: &str = "--apply-release";
const CAPS: [usize; 3] = [2 << 20, 4096, 32 << 20];
const IMAGE: u64 = 32 << 20;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetNamedPipeServerProcessId(pipe: RawHandle, pid: *mut u32) -> i32;
}

pub(super) fn image(path: &Path) -> Result<(File, Vec<u8>), ()> {
    let m = path.symlink_metadata().map_err(|_| ())?;
    if !m.is_file()
        || m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || !(1..=IMAGE).contains(&m.len())
    {
        return Err(());
    }
    let file = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
        .map_err(|_| ())?;
    identity(&file).ok_or(())?;
    let mut bytes = Vec::new();
    (&file)
        .take(IMAGE + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| ())?;
    (bytes.len() as u64 == m.len())
        .then_some((file, bytes))
        .ok_or(())
}

fn name(bytes: &[u8], nonce: &[u8; 16]) -> String {
    use std::fmt::Write;
    let mut ctx = digest::Context::new(&digest::SHA256);
    ctx.update(bytes);
    ctx.update(nonce);
    let mut out = String::from(".kirizen-update-");
    for b in ctx.finish().as_ref() {
        write!(&mut out, "{b:02x}").unwrap();
    }
    out.push_str(".exe");
    out
}

pub(super) fn spawn(meta: &[u8], sig: &[u8], archive: &[u8], unattended: bool) -> Result<(), ()> {
    let parts = [meta, sig, archive];
    if parts
        .iter()
        .zip(CAPS)
        .any(|(p, cap)| p.is_empty() || p.len() > cap)
    {
        return Err(());
    }
    let settings = std::env::current_exe().map_err(|_| ())?;
    if settings.file_name() != Some(SETTINGS.as_ref()) {
        return Err(());
    }
    let (_source, bytes) = image(&settings)?;
    let mut nonce = [0; 16];
    SystemRandom::new().fill(&mut nonce).map_err(|_| ())?;
    let path = settings.with_file_name(name(&bytes, &nonce));
    let mut out = File::create_new(&path).map_err(|_| ())?;
    let launch = (|| {
        out.write_all(&bytes)
            .and_then(|_| out.sync_all())
            .map_err(|_| ())?;
        drop(out);
        // Deny replacement or modification until CreateProcess has mapped this image.
        let (_pin, on_disk) = image(&path)?;
        if bytes != on_disk {
            return Err(());
        }
        let mut cmd = Command::new(&path);
        #[cfg(not(test))]
        cmd.arg(FLAG);
        #[cfg(test)]
        cmd.args(["--exact", "updates::helper::handoff_child", "--nocapture"]);
        cmd.stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| ())
    })();
    let mut child = launch.inspect_err(|_| {
        let _ = fs::remove_file(&path);
    })?;
    let mut pipe = child.stdin.take().ok_or(())?;
    pipe.write_all(&nonce).map_err(|_| ())?;
    for part in parts {
        pipe.write_all(&(part.len() as u32).to_le_bytes())
            .map_err(|_| ())?;
        pipe.write_all(part).map_err(|_| ())?;
    }
    pipe.write_all(&[u8::from(unattended)]).map_err(|_| ())?;
    drop(pipe);
    // Keep Settings alive for the kernel identity check even for small payloads.
    let mut ack = [0];
    let mut output = child.stdout.take().ok_or(())?;
    loop {
        output.read_exact(&mut ack).map_err(|_| ())?;
        if !cfg!(test) || ack == [1] {
            break;
        }
    }
    (ack == [1]).then_some(()).ok_or(())
}

fn from_settings(input: &io::Stdin, expected: &Path) -> Result<(), ()> {
    let mut pid = 0;
    // SAFETY: stdin is borrowed for this call and pid is a writable DWORD.
    // The local anonymous pipe server is created by Settings, not inherited
    // from a caller-selected command line or determined by an environment PID.
    if unsafe { GetNamedPipeServerProcessId(input.as_raw_handle(), &mut pid) } == 0 {
        return Err(());
    }
    // SAFETY: query only, with no inheritance. Transfer the sole non-null handle.
    let process = unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if handle.is_null() {
            return Err(());
        }
        OwnedHandle::from_raw_handle(handle)
    };
    let mut path = vec![0u16; 32768];
    let mut count = path.len() as u32;
    // SAFETY: the live process handle and writable wide buffer cover this call.
    if unsafe {
        QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut count)
    } == 0
    {
        return Err(());
    }
    let actual = PathBuf::from(OsString::from_wide(&path[..count as usize]));
    (actual == expected).then_some(()).ok_or(())
}

fn identity(file: &File) -> Option<[u32; 3]> {
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the borrowed file and initialized result live through the call.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut info) } == 0
        || info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT != 0
        || info.nNumberOfLinks != 1
    {
        return None;
    }
    Some([
        info.dwVolumeSerialNumber,
        info.nFileIndexHigh,
        info.nFileIndexLow,
    ])
}

// The running helper can remain mapped even after acknowledgement. Transfer
// a read-only pin to a bounded, noninteractive invocation of verified Settings.
// Neither an arbitrary path nor a directory scan can select a deletion target.
pub(super) fn retire_after_exit(settings: &Path, nonce: &[u8; 16], bytes: &[u8]) {
    let Ok(path) = std::env::current_exe() else {
        return;
    };
    let Ok(pin) = OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
        .open(path)
    else {
        return;
    };
    if identity(&pin).is_none() {
        return;
    }
    // The test archive's 75-byte Settings stub starts with MZ and a PE
    // signature but has no COFF header. Asking the Windows loader to run
    // it opens a modal error while the helper holds the installation lease.
    if !bytes.starts_with(b"MZ") || (cfg!(test) && bytes.len() < 64 + 4 + 20) {
        return;
    }
    let Some(root) = settings.parent() else {
        return;
    };
    let _ = Command::new(settings)
        .current_dir(root)
        .arg(FLAG)
        .arg(format!("--retire-{:032x}", u128::from_le_bytes(*nonce)))
        .stdin(Stdio::from(pin))
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

fn finish_retirement(arg: &str) -> Option<()> {
    let exe = std::env::current_exe().ok()?;
    if exe.file_name()? != SETTINGS
        || arg.len() != 32
        || !arg.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return None;
    }
    let nonce = u128::from_str_radix(arg, 16).ok()?.to_le_bytes();
    let pin = File::from(io::stdin().as_handle().try_clone_to_owned().ok()?);
    let id = identity(&pin)?;
    let meta = pin.metadata().ok()?;
    if !meta.is_file() || !(1..=IMAGE).contains(&meta.len()) {
        return None;
    }
    let mut bytes = Vec::new();
    (&pin).take(IMAGE + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 != meta.len() {
        return None;
    }
    let path = exe.with_file_name(name(&bytes, &nonce));
    for _ in 0..60 {
        if let Ok(file) = OpenOptions::new()
            .access_mode(DELETE | FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT)
            .open(&path)
        {
            if identity(&file)? != id {
                return None;
            }
            let info = FILE_DISPOSITION_INFO_EX {
                Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
            };
            // SAFETY: delete only through the single-link handle matched to
            // the inherited pin. The input and handle outlive this call.
            if unsafe {
                SetFileInformationByHandle(
                    file.as_raw_handle(),
                    FileDispositionInfoEx,
                    std::ptr::from_ref(&info).cast(),
                    std::mem::size_of_val(&info) as u32,
                )
            } != 0
            {
                return Some(());
            }
            // Filesystems without POSIX disposition can mark the same file
            // for deletion on the last close, including our inherited pin.
            let fallback = FILE_DISPOSITION_INFO { DeleteFile: true };
            // SAFETY: same verified handle as above, matching input size.
            if unsafe {
                SetFileInformationByHandle(
                    file.as_raw_handle(),
                    FileDispositionInfo,
                    std::ptr::from_ref(&fallback).cast(),
                    std::mem::size_of_val(&fallback) as u32,
                )
            } != 0
            {
                return Some(());
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    None
}

fn receive() -> io::Result<()> {
    let invalid = || io::Error::from(io::ErrorKind::InvalidData);
    let path = std::env::current_exe()?;
    let parent = path.with_file_name(SETTINGS);
    let stdin = io::stdin();
    from_settings(&stdin, &parent).map_err(|_| invalid())?;
    let mut input = stdin.lock();
    let mut nonce = [0; 16];
    input.read_exact(&mut nonce)?;
    {
        let (_source, settings) = image(&parent).map_err(|_| invalid())?;
        if path != parent.with_file_name(name(&settings, &nonce))
            || image(&path).map_err(|_| invalid())?.1 != settings
        {
            return Err(invalid());
        }
    }
    let mut frame = |cap| {
        let mut len = [0; 4];
        input.read_exact(&mut len)?;
        let n = u32::from_le_bytes(len) as usize;
        if !(1..=cap).contains(&n) {
            return Err(invalid());
        }
        let mut data = vec![0; n];
        input.read_exact(&mut data)?;
        Ok(data)
    };
    let meta = frame(CAPS[0])?;
    let sig = frame(CAPS[1])?;
    let archive = frame(CAPS[2])?;
    let mut policy = [0];
    input.read_exact(&mut policy)?;
    if policy[0] > 1 || input.read(&mut [0])? != 0 {
        return Err(invalid());
    }
    let digest = digest::digest(&digest::SHA256, &image(&path).map_err(|_| invalid())?.1);
    io::stdout().write_all(&[1])?;
    io::stdout().flush()?;
    if super::delivery::apply_windows(
        &meta,
        &sig,
        &archive,
        policy[0] == 1,
        digest.as_ref(),
        &nonce,
    )
    .is_err()
    {
        if !cfg!(test) {
            crate::locale::set_language(crate::config::load().unwrap_or_default().language);
            crate::locale::error(crate::locale::tr((
                "Update failed. Close all Kirizen windows, check folder permissions and retry from Settings. If interrupted, reinstall from the verified release package.",
                "Обновление не удалось. Закройте окна Kirizen, проверьте права на папку и повторите попытку в настройках. Если обновление прервалось, переустановите программу из проверенного пакета.",
            )));
        }
        // Keep the image pinned through launch. After a partial Inno rename
        // the successor must be authenticated independently of the old copy.
        if let Ok((_pin, bytes)) = image(&parent) {
            if digest::digest(&digest::SHA256, &bytes).as_ref() == digest.as_ref() {
                retire_after_exit(&parent, &nonce, &bytes);
            } else {
                let _ = super::delivery::retire_interrupted(
                    &meta, &sig, &archive, &parent, &bytes, &nonce,
                );
            }
        }
        if cfg!(test) {
            return Err(invalid());
        }
    }
    Ok(())
}

/// Dispatch before acquiring the application lease. Invalid invocations never
/// fall through to ordinary Settings, onboarding or automatic discovery.
pub fn dispatch() -> bool {
    let mut args = std::env::args_os().skip(1);
    if !args.any(|a| a == FLAG) {
        // A stranded helper copy is not a second Settings entry point.
        return std::env::current_exe().is_ok_and(|path| {
            path.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(".kirizen-update-"))
        });
    }
    if let Some(arg) = args.next() {
        if std::env::args_os().count() == 3
            && let Some(nonce) = arg.to_str().and_then(|a| a.strip_prefix("--retire-"))
        {
            let _ = finish_retirement(nonce);
        }
    } else if std::env::args_os().count() == 2 {
        // Before acknowledgement the waiting parent is responsible for errors.
        let _ = receive();
    }
    true
}

#[test]
fn handoff_child() {
    if std::env::current_exe()
        .unwrap()
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with(".kirizen-update-")
    {
        receive().unwrap();
    }
}
