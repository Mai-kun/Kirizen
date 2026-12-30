//! Unpackaged Win32 identity and one-shot local COM activation. The shell
//! routes a capture to the exact executable that published it, even when
//! a production installation and several portable previews coexist.
use ring::digest::{SHA256, digest};
use std::{
    ffi::c_void,
    path::Path,
    ptr::{null, null_mut},
    sync::mpsc::{SyncSender, sync_channel},
    time::Duration,
};
use windows::{
    Win32::{
        Foundation::{CLASS_E_NOAGGREGATION, E_INVALIDARG, E_POINTER, E_UNEXPECTED},
        System::Com::{
            CLSCTX_LOCAL_SERVER, CoRegisterClassObject, CoRevokeClassObject, IClassFactory,
            IClassFactory_Impl, REGCLS_SINGLEUSE,
        },
        UI::Notifications::{
            INotificationActivationCallback, INotificationActivationCallback_Impl,
            NOTIFICATION_USER_INPUT_DATA,
        },
    },
    core::{BOOL, GUID, IUnknown, Interface, PCWSTR, Ref, Result, implement},
};
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    Storage::FileSystem::GetDriveTypeW,
    System::Registry::*,
};

pub(super) struct Identity {
    pub(super) app: String,
    class: GUID,
    exe: String,
}

impl Identity {
    pub(super) fn current() -> Option<Self> {
        let mut path = std::env::current_exe().ok()?;
        if path
            .file_name()?
            .eq_ignore_ascii_case("kirizen-recorder.exe")
        {
            // Both companions share the screenshot app's activation server.
            path.set_file_name("kirizen.exe");
            if !path.symlink_metadata().ok()?.is_file() {
                return None;
            }
        }
        let path = path.canonicalize().ok()?;
        let exe = path.to_str()?;
        let exe = exe.strip_prefix(r"\\?\").unwrap_or(exe);
        let [drive, b':', b'\\', ..] = exe.as_bytes() else {
            return None;
        };
        let root = [u16::from(*drive), 58, 92, 0];
        // SAFETY: a local terminated drive root valid throughout the call.
        if !matches!(unsafe { GetDriveTypeW(root.as_ptr()) }, 2 | 3 | 6) {
            return None;
        }
        Self::for_path(exe)
    }

    fn for_path(exe: &str) -> Option<Self> {
        if exe.contains(['\0', '"']) || !Path::new(exe).is_absolute() {
            return None;
        }
        // Stable across binary upgrades at one path. The digest separates
        // namespaces, not a credential. Registration also checks full paths.
        let key = digest(&SHA256, format!("Kirizen.Toast.v1\0{exe}").as_bytes());
        let id = u128::from_be_bytes(key.as_ref()[..16].try_into().ok()?);
        Some(Self {
            app: format!("Mai-kun.Kirizen.Toast.{id:032x}"),
            class: GUID::from_u128(id),
            exe: exe.to_owned(),
        })
    }

    fn specs(&self, icon: &Path) -> Option<[KeySpec; 3]> {
        let clsid = format!("{{{:?}}}", self.class);
        let class = format!(r"Software\Classes\CLSID\{clsid}");
        let server = format!(r"{class}\LocalServer32");
        let command = format!(r#""{}" --notification-server"#, self.exe);
        Some([
            KeySpec {
                name: class,
                values: vec![],
                children: 1,
            },
            KeySpec {
                name: server,
                values: vec![("", command), ("ServerExecutable", self.exe.clone())],
                children: 0,
            },
            KeySpec {
                name: format!(r"Software\Classes\AppUserModelId\{}", self.app),
                values: vec![
                    ("DisplayName", "Kirizen".into()),
                    ("CustomActivator", clsid),
                    ("IconUri", icon.to_str()?.to_owned()),
                ],
                children: 0,
            },
        ])
    }

    /// The only usable states are entirely absent and entirely owned. Never
    /// take over a partial or externally edited registration.
    pub(super) fn registered(&self, icon: &Path) -> Option<bool> {
        let [class, server, app] = self.specs(icon)?;
        match (class.matches()?, server.matches()?, app.matches()?) {
            (false, false, false) => Some(false),
            (true, true, true) => Some(true),
            _ => None,
        }
    }

    pub(super) fn register(&self, icon: &Path) -> Option<()> {
        let specs = self.specs(icon)?;
        for (i, key) in specs.iter().enumerate() {
            if key.create().is_none() {
                // Undo only new keys created by this request. A concurrent
                // writer may have won the race to create the first key.
                for previous in specs[..i].iter().rev() {
                    let _ = previous.delete();
                }
                return None;
            }
        }
        Some(())
    }

    pub(super) fn remove(&self, icon: &Path) -> Option<()> {
        if self.registered(icon)? {
            for key in self.specs(icon)?.iter().rev() {
                key.delete()?;
            }
        }
        Some(())
    }

    /// Each shell activation connects to a fresh server. SINGLEUSE removes
    /// this factory from view on first connection. Revoke before opening
    /// any editor so a subsequent click can launch an independent document.
    pub(super) fn wait(self) -> Option<String> {
        let (sender, receiver) = sync_channel(1);
        let factory: IClassFactory = Factory {
            app: self.app,
            sender,
        }
        .into();
        // SAFETY: the calling thread owns an MTA guard. COM retains the
        // factory, whose data can be shared by MTA threads until release.
        let cookie = unsafe {
            CoRegisterClassObject(&self.class, &factory, CLSCTX_LOCAL_SERVER, REGCLS_SINGLEUSE)
        }
        .ok()?;
        let id = receiver.recv_timeout(Duration::from_secs(15)).ok();
        // SAFETY: one revoke for the successful registration above. Even
        // a single-use class needs revocation. No outstanding UI callbacks.
        let _ = unsafe { CoRevokeClassObject(cookie) };
        id
    }
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: one successful open or create. Never a predefined root.
        unsafe { RegCloseKey(self.0) };
    }
}

struct KeySpec {
    name: String,
    values: Vec<(&'static str, String)>,
    children: u32,
}

impl KeySpec {
    fn matches(&self) -> Option<bool> {
        let mut handle = null_mut();
        // SAFETY: terminated subkey name, writable output slot.
        match unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                wide(&self.name).as_ptr(),
                0,
                KEY_READ,
                &mut handle,
            )
        } {
            ERROR_FILE_NOT_FOUND => return Some(false),
            ERROR_SUCCESS => (),
            _ => return None,
        }
        let key = Key(handle);
        let (mut children, mut values) = (0, 0);
        // SAFETY: opened key and live output slots. Other results unused.
        let status = unsafe {
            RegQueryInfoKeyW(
                key.0,
                null_mut(),
                null_mut(),
                null(),
                &mut children,
                null_mut(),
                null_mut(),
                &mut values,
                null_mut(),
                null_mut(),
                null_mut(),
                null_mut(),
            )
        };
        if status != ERROR_SUCCESS
            || values as usize != self.values.len()
            || children != self.children
        {
            return None;
        }
        for (name, value) in &self.values {
            let expected = wide(value);
            let mut found = vec![0u16; expected.len()];
            let mut len = size_of_val(found.as_slice()) as u32;
            let mut kind = 0;
            // SAFETY: live key, terminated name, output buffer sized in
            // bytes. Compare the whole REG_SZ without executing any data.
            let status = unsafe {
                RegQueryValueExW(
                    key.0,
                    wide(name).as_ptr(),
                    null(),
                    &mut kind,
                    found.as_mut_ptr().cast(),
                    &mut len,
                )
            };
            if status != ERROR_SUCCESS
                || kind != REG_SZ
                || len as usize != size_of_val(expected.as_slice())
                || expected != found
            {
                return None;
            }
        }
        Some(true)
    }

    fn create(&self) -> Option<()> {
        let mut handle = null_mut();
        let mut disposition = 0;
        // SAFETY: terminated name, default security, writable output slots.
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                wide(&self.name).as_ptr(),
                0,
                null(),
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                null(),
                &mut handle,
                &mut disposition,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let key = Key(handle);
        if disposition != REG_CREATED_NEW_KEY {
            return None;
        }
        for (name, value) in &self.values {
            let data = wide(value);
            // SAFETY: key created by this call, both strings terminated.
            // Byte count includes the REG_SZ terminator.
            let status = unsafe {
                RegSetValueExW(
                    key.0,
                    wide(name).as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast(),
                    size_of_val(data.as_slice()) as u32,
                )
            };
            if status != ERROR_SUCCESS {
                let _ = self.delete();
                return None;
            }
        }
        Some(())
    }

    fn delete(&self) -> Option<()> {
        // SAFETY: fresh or previously matched key, HKCU only. A nonrecursive
        // delete fails if new subkeys appeared. Windows has no atomic compare
        // and delete against another same-account writer.
        let status = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, wide(&self.name).as_ptr()) };
        (status == ERROR_SUCCESS).then_some(())
    }
}

#[implement(IClassFactory)]
struct Factory {
    app: String,
    sender: SyncSender<String>,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<'_, IUnknown>,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> Result<()> {
        if out.is_null() || iid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: IClassFactory supplies one writable interface pointer.
        unsafe { out.write(null_mut()) };
        if !outer.is_null() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let callback: INotificationActivationCallback = Handler {
            app: self.app.clone(),
            sender: self.sender.clone(),
        }
        .into();
        // SAFETY: both pointers come from COM and were checked for null.
        // QueryInterface retains a separate reference for the caller.
        unsafe { callback.query(iid, out) }.ok()
    }

    fn LockServer(&self, _lock: BOOL) -> Result<()> {
        Ok(())
    }
}

#[implement(INotificationActivationCallback)]
struct Handler {
    app: String,
    sender: SyncSender<String>,
}

impl INotificationActivationCallback_Impl for Handler_Impl {
    fn Activate(
        &self,
        app: &PCWSTR,
        args: &PCWSTR,
        _data: *const NOTIFICATION_USER_INPUT_DATA,
        count: u32,
    ) -> Result<()> {
        if app.is_null() || args.is_null() || count != 0 {
            return Err(E_INVALIDARG.into());
        }
        // SAFETY: the COM marshaler supplies terminated strings valid for
        // this call. Copy only an exact application match and capture token.
        let (app, token) = unsafe { (app.as_wide(), args.as_wide()) };
        if !app.iter().copied().eq(self.app.encode_utf16()) || token.len() != 32 {
            return Err(E_INVALIDARG.into());
        }
        let id = String::from_utf16(token).map_err(|_| E_INVALIDARG)?;
        if !super::valid(&id) {
            return Err(E_INVALIDARG.into());
        }
        self.sender.try_send(id).map_err(|_| E_UNEXPECTED.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_bound_activator_uses_a_quoted_command_and_unquoted_server() {
        let exe = r"C:\Test folder\kirizen.exe";
        let a = Identity::for_path(exe).unwrap();
        let b = Identity::for_path(r"C:\Other\kirizen.exe").unwrap();
        assert_ne!(a.app, b.app);
        assert_ne!(a.class, b.class);
        assert_eq!(a.app, Identity::for_path(exe).unwrap().app);
        assert!(Identity::for_path("relative.exe").is_none());
        let [_, server, app] = a.specs(Path::new(r"C:\Cache\logo.png")).unwrap();
        assert!(app.name.ends_with(&a.app));
        assert_eq!(
            server.values[0].1,
            format!(r#""{exe}" --notification-server"#)
        );
        assert_eq!(server.values[1].1, exe);
    }

    #[test]
    fn activation_accepts_only_the_expected_opaque_reference() {
        let (sender, receiver) = sync_channel(1);
        let callback: INotificationActivationCallback = Handler {
            app: "Kirizen.A".into(),
            sender,
        }
        .into();
        let app = wide("Kirizen.A");
        let id = "0123456789abcdef0123456789abcdef";
        // SAFETY: invoke a local implementation using terminated test
        // strings and no input data. No shell, registry or clipboard I/O.
        unsafe {
            let app = PCWSTR(app.as_ptr());
            let token = wide(id);
            let args = PCWSTR(token.as_ptr());
            assert!(
                callback
                    .Activate(PCWSTR(wide("Kirizen.B").as_ptr()), args, &[])
                    .is_err()
            );
            assert!(callback.Activate(app, PCWSTR::null(), &[]).is_err());
            assert!(
                callback
                    .Activate(app, PCWSTR(wide(r"C:\file.png").as_ptr()), &[])
                    .is_err()
            );
            assert!(receiver.try_recv().is_err());
            callback.Activate(app, args, &[]).unwrap();
        }
        assert_eq!(receiver.try_recv().unwrap(), id);
    }
}
