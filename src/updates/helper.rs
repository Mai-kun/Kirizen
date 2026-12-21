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
        io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use windows_sys::Win32::{
    Storage::FileSystem::{
        DELETE, FILE_ATTRIBUTE_REPARSE_POINT, FILE_DISPOSITION_FLAG_DELETE,
        FILE_DISPOSITION_FLAG_POSIX_SEMANTICS, FILE_DISPOSITION_INFO_EX, FILE_SHARE_READ,
        FileDispositionInfoEx, SetFileInformationByHandle,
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

fn image(path: &Path) -> Result<(File, Vec<u8>), ()> {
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
        .open(path)
        .map_err(|_| ())?;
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

fn retire(path: &Path) {
    // Best effort, scoped to this verified, freshly-created copy. Some file
    // systems cannot unlink a mapped executable. Never sweep old helper names.
    if let Ok(file) = OpenOptions::new().access_mode(DELETE).open(path) {
        let info = FILE_DISPOSITION_INFO_EX {
            Flags: FILE_DISPOSITION_FLAG_DELETE | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
        };
        // SAFETY: synchronous disposition of the open file only. The input
        // structure remains live and the file handle closes at scope exit.
        unsafe {
            SetFileInformationByHandle(
                file.as_raw_handle(),
                FileDispositionInfoEx,
                std::ptr::from_ref(&info).cast(),
                std::mem::size_of_val(&info) as u32,
            );
        }
    }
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
    retire(&path);
    io::stdout().write_all(&[1])?;
    io::stdout().flush()?;
    if super::delivery::apply_windows(&meta, &sig, &archive, policy[0] == 1, digest.as_ref())
        .is_err()
    {
        if cfg!(test) {
            return Err(invalid());
        }
        crate::locale::set_language(crate::config::load().unwrap_or_default().language);
        crate::locale::error(crate::locale::tr((
            "Update failed. Close all Kirizen windows, check folder permissions and retry from Settings. If interrupted, reinstall from the verified release package.",
            "Обновление не удалось. Закройте окна Kirizen, проверьте права на папку и повторите попытку в настройках. Если обновление прервалось, переустановите программу из проверенного пакета.",
        )));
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
    if std::env::args_os().count() == 2 {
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
