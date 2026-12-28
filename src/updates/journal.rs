//! Write-ahead intent. Only the authenticated release can supply replacement
//! bytes. Scratch directories, previous helper images and backup names are
//! never inputs to recovery. Writers hold the exclusive installation lease.
use super::*;
use std::{
    fs,
    io::{Read, Write},
};
const NAME: &str = ".kirizen-pending-v1";

pub(super) fn pending(root: &Path) -> Result<bool, ()> {
    match root.join(NAME).symlink_metadata() {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(_) => Err(()),
    }
}

#[derive(PartialEq)]
pub(super) struct Intent<'a> {
    pub meta: &'a [u8],
    pub sig: &'a [u8],
    pub bytes: &'a [u8],
}

pub(super) fn read<T>(
    root: &Path,
    use_data: impl FnOnce(Intent) -> Result<T, ()>,
) -> Result<T, ()> {
    transaction::validate(root).map_err(|_| ())?;
    let path = root.join(NAME);
    transaction::regular(&path)?;
    let mut data = Vec::new();
    File::open(path)
        .map_err(|_| ())?
        .take((LIMIT + MAX + 69) as u64)
        .read_to_end(&mut data)
        .map_err(|_| ())?;
    let (size, rest) = data.split_at_checked(4).ok_or(())?;
    let n = u32::from_le_bytes(size.try_into().map_err(|_| ())?) as usize;
    let (sig, rest) = rest.split_at_checked(64).ok_or(())?;
    let (meta, bytes) = rest.split_at_checked(n).ok_or(())?;
    if meta.len() > LIMIT || bytes.len() > MAX {
        return Err(());
    }
    use_data(Intent { meta, sig, bytes })
}

// Only retire a failed first attempt if the complete previously installed
// executable set is still byte-identical. An interrupted replay can never
// use its starting (possibly mixed) tree as evidence of rollback.
pub(super) fn snapshot(root: &Path) -> Result<Vec<String>, ()> {
    MEMBERS[..MEMBERS.len() - usize::from(cfg!(windows))]
        .iter()
        .map(|name| {
            let p = root.join(name);
            transaction::regular(&p)?;
            let mut bytes = Vec::new();
            File::open(p)
                .map_err(|_| ())?
                .take((64 << 20) + 1)
                .read_to_end(&mut bytes)
                .map_err(|_| ())?;
            if bytes.len() > 64 << 20 {
                return Err(());
            }
            Ok(hash(&bytes))
        })
        .collect()
}

impl Intent<'_> {
    // A surviving helper can retire itself after Setup changed Settings
    // but failed before advancing registration. This is not a replay.
    // Require a fresh, strictly newer signed offer and the exact same
    // journal, package and pinned companion image. Leave the intent intact.
    #[cfg(windows)]
    pub(super) fn permits_retirement(
        &self,
        root: &Path,
        received: &Intent<'_>,
        pinned_image: &[u8],
    ) -> bool {
        self == received
            && self.authenticate(root, false).is_ok_and(|release| {
                release.name.ends_with(SINGLE)
                    && release.payload["kirizen-settings.exe"] == hash(pinned_image)
            })
    }

    fn authenticate(&self, root: &Path, replay: bool) -> Result<Release, ()> {
        #[cfg(test)]
        let test = fs::read(root.join("fixture.pub")).ok();
        #[cfg(test)]
        let key = test.as_deref().unwrap_or(&SPKI[12..]);
        #[cfg(not(test))]
        let key = &SPKI[12..];
        #[cfg(windows)]
        let suffix = if root.join("kirizen.portable").try_exists().map_err(|_| ())? {
            SUFFIX
        } else {
            SINGLE
        };
        #[cfg(target_os = "linux")]
        let suffix = {
            let _ = root;
            SUFFIX
        };
        let release = authenticate_mode(self.meta, self.sig, key, now()?, suffix, false, replay)?;
        release.verify(self.bytes)?;
        Ok(release)
    }
    fn publish(&self, root: &Path) -> Result<(), ()> {
        use ring::rand::{SecureRandom, SystemRandom};
        let mut nonce = [0u8; 16];
        SystemRandom::new().fill(&mut nonce).map_err(|_| ())?;
        let tmp = root.join(format!(
            ".kirizen-intent-{:032x}",
            u128::from_le_bytes(nonce)
        ));
        let mut file = File::create_new(&tmp).map_err(|_| ())?;
        let result = (|| {
            for chunk in [
                &(self.meta.len() as u32).to_le_bytes()[..],
                self.sig,
                self.meta,
                self.bytes,
            ] {
                file.write_all(chunk).map_err(|_| ())?;
            }
            file.sync_all().map_err(|_| ())?;
            drop(file);
            #[cfg(test)]
            checkpoint("staged");
            transaction::replace(&tmp, &root.join(NAME), false).map_err(|_| ())?;
            transaction::sync_dir(root).map_err(|_| ())
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
    pub(super) fn complete(&self, root: &Path, replay: bool) -> Result<(), ()> {
        transaction::validate(root).map_err(|_| ())?;
        let release = self.authenticate(root, replay)?;
        let original = if replay {
            None
        } else {
            let original = snapshot(root)?;
            self.publish(root)?;
            Some(original)
        };
        #[cfg(test)]
        checkpoint("intent");
        if release.install(root, self.bytes).is_err() {
            if let Some(original) = original
                && snapshot(root)? == original
            {
                transaction::sync_dir(root).map_err(|_| ())?;
                fs::remove_file(root.join(NAME)).map_err(|_| ())?;
                transaction::sync_dir(root).map_err(|_| ())?;
            }
            return Err(());
        }
        #[cfg(test)]
        checkpoint("installed");
        transaction::sync_dir(root).map_err(|_| ())?;
        #[cfg(test)]
        checkpoint("synced");
        fs::remove_file(root.join(NAME)).map_err(|_| ())?;
        #[cfg(test)]
        checkpoint("retired");
        transaction::sync_dir(root).map_err(|_| ())
    }
}
#[cfg(test)]
fn checkpoint(point: &str) {
    if std::env::var("KZ_KILL_AT").as_deref() == Ok(point) {
        std::process::exit(87)
    }
}

#[cfg(windows)]
pub(super) fn resume(root: &Path) -> Result<(), ()> {
    let _shared = lock(root, false)?;
    read(root, |intent| {
        intent.authenticate(root, true)?;
        let settings = root.join("kirizen-settings.exe");
        transaction::regular(&settings)?;
        if std::env::current_exe().map_err(|_| ())? != settings {
            std::process::Command::new(settings)
                .current_dir(root)
                .spawn()
                .map_err(|_| ())?;
            return Ok(());
        }
        super::super::helper::spawn(intent.meta, intent.sig, intent.bytes, false)
    })
}

#[cfg(target_os = "linux")]
pub(super) fn resume(root: &Path) -> Result<(), ()> {
    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe().map_err(|_| ())?;
    if exe != root.join("kirizen") && exe != root.join("kirizen-recorder") {
        return Err(());
    }
    let guard = lock(root, true)?;
    read(root, |intent| intent.complete(root, true))?;
    drop(guard);
    let _ = std::process::Command::new(exe)
        .args(std::env::args_os().skip(1))
        .exec();
    Err(())
}
