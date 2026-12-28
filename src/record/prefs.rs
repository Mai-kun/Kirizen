//! Recorder-only preferences. Version 1 stores fixed menu choices by index,
//! but stores endpoint identities verbatim, never device order or mic consent.
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN,
    FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_OPEN_NO_RECALL, FILE_FLAG_OPEN_REPARSE_POINT,
};

const LIMIT: usize = 16 * 1024;
const FLAGS: u32 = FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_OPEN_NO_RECALL;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Preferences {
    pub format: usize,
    // FPS, resolution, bitrate/palette, encoder/duration.
    pub mp4: [usize; 4],
    pub gif: [usize; 4],
    pub system: String,
    pub preferred_mic: String,
    pub gain: [usize; 2],
    pub cursor: usize,
    pub countdown: usize,
    pub pause: usize,
    pub stop: usize,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            format: 0,
            mp4: [0, 2, 1, 0],
            gif: [1, 1, 0, 1],
            system: String::new(),
            preferred_mic: String::new(),
            gain: [3, 3],
            cursor: 0,
            countdown: 1,
            pause: 3,
            stop: 4,
        }
    }
}

impl Preferences {
    pub fn shortcut_conflict(&self) -> bool {
        self.pause != 0 && self.pause == self.stop
    }

    fn valid(&self) -> bool {
        self.format <= 1
            && matches!(self.mp4, [0..=1, 0..=2, 0..=3, 0..=1])
            && matches!(self.gif, [0..=2, 0..=2, 0..=1, 0..=3])
            && matches!(self.gain, [0..=3, 0..=3])
            && self.cursor <= 1
            && self.countdown <= 2
            && self.pause <= 4
            && self.stop <= 4
            && !self.shortcut_conflict()
            && [&self.system, &self.preferred_mic]
                .into_iter()
                .all(|id| id.len() <= 4096 && !id.chars().any(char::is_control))
    }

    fn encode(&self) -> io::Result<String> {
        if !self.valid() {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let [fps, size, bitrate, encoder] = self.mp4;
        let [gif_fps, gif_size, palette, duration] = self.gif;
        Ok(format!(
            "version=1\nformat={}\nmp4={fps},{size},{bitrate},{encoder}\n\
             gif={gif_fps},{gif_size},{palette},{duration}\n\
             system={}\npreferred_mic={}\ngain={},{}\ncursor={}\ncountdown={}\npause={}\nstop={}\n",
            self.format,
            self.system,
            self.preferred_mic,
            self.gain[0],
            self.gain[1],
            self.cursor,
            self.countdown,
            self.pause,
            self.stop
        ))
    }

    fn parse(text: &str) -> Option<Self> {
        fn indices<const N: usize>(value: &str) -> Option<[usize; N]> {
            let mut fields = value.split(',');
            let mut result = [0; N];
            for index in &mut result {
                *index = fields.next()?.parse().ok()?;
            }
            fields.next().is_none().then_some(result)
        }
        let mut lines = text.lines();
        if text.len() > LIMIT || lines.next()? != "version=1" {
            return None;
        }
        let mut value = |key: &str| lines.next()?.strip_prefix(key);
        let prefs = Self {
            format: value("format=")?.parse().ok()?,
            mp4: indices(value("mp4=")?)?,
            gif: indices(value("gif=")?)?,
            system: value("system=")?.to_owned(),
            preferred_mic: value("preferred_mic=")?.to_owned(),
            gain: indices(value("gain=")?)?,
            cursor: value("cursor=")?.parse().ok()?,
            countdown: value("countdown=")?.parse().ok()?,
            pause: value("pause=")?.parse().ok()?,
            stop: value("stop=")?.parse().ok()?,
        };
        (lines.next().is_none() && prefs.valid()).then_some(prefs)
    }
}

// Use the screenshot settings location policy without touching its contents.
// As with settings.ini the local profile or portable directory must be private.
fn check(path: &Path, directory: bool) -> io::Result<bool> {
    let forbidden = FILE_ATTRIBUTE_REPARSE_POINT
        | FILE_ATTRIBUTE_OFFLINE
        | FILE_ATTRIBUTE_RECALL_ON_OPEN
        | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS;
    match path.symlink_metadata() {
        Ok(m)
            if m.file_attributes() & forbidden == 0
                && (if directory { m.is_dir() } else { m.is_file() }) =>
        {
            Ok(true)
        }
        Ok(_) => Err(io::ErrorKind::InvalidInput.into()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

fn read(path: &Path) -> io::Result<Option<String>> {
    if !check(path.parent().ok_or(io::ErrorKind::InvalidInput)?, true)? || !check(path, false)? {
        return Ok(None);
    }
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(FLAGS)
        .open(path)?;
    let mut text = String::new();
    file.take(LIMIT as u64 + 1).read_to_string(&mut text)?;
    if text.len() > LIMIT {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(Some(text))
}

pub struct Store {
    path: PathBuf,
    original: Option<String>,
    saved: Preferences,
}

impl Store {
    pub fn load() -> io::Result<Self> {
        let path = kirizen::config::path().map_err(|_| io::ErrorKind::InvalidInput)?;
        Self::open(path.with_file_name("recorder.ini"))
    }

    fn open(path: PathBuf) -> io::Result<Self> {
        let original = read(&path)?;
        let saved = match &original {
            Some(text) => Preferences::parse(text).ok_or(io::ErrorKind::InvalidData)?,
            None => Preferences::default(),
        };
        Ok(Self {
            path,
            original,
            saved,
        })
    }

    pub fn preferences(&self) -> Preferences {
        self.saved.clone()
    }

    // Closing a draft with conflicting shortcuts must not discard unrelated
    // edits or persist a pair that the recorder cannot register on restart.
    pub fn restore_conflicting_shortcuts(&self, draft: &mut Preferences) -> bool {
        if !draft.shortcut_conflict() {
            return false;
        }
        (draft.pause, draft.stop) = (self.saved.pause, self.saved.stop);
        true
    }

    pub fn save(&mut self, next: &Preferences) -> io::Result<()> {
        if *next == self.saved {
            return Ok(());
        }
        let text = next.encode()?;
        let directory = self.path.parent().ok_or(io::ErrorKind::InvalidInput)?;
        if !check(directory, true)? {
            fs::create_dir(directory)?;
        }
        let lock = self.path.with_extension("lock");
        check(&lock, false)?;
        let _guard = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .share_mode(0)
            .custom_flags(FLAGS)
            .open(lock)?;
        // Serialize cooperating writers across sessions. A deletion, edit or
        // newly incompatible file since load also prevents replacement.
        if read(&self.path)? != self.original {
            return Err(io::ErrorKind::AlreadyExists.into());
        }
        let stamp = std::time::UNIX_EPOCH
            .elapsed()
            .unwrap_or_default()
            .as_nanos();
        let stage = self
            .path
            .with_extension(format!("tmp-{}-{stamp}", std::process::id()));
        let mut file = File::create_new(&stage)?;
        let written = file
            .write_all(text.as_bytes())
            .and_then(|_| file.sync_all());
        drop(file);
        if let Err(e) = written.and_then(|_| fs::rename(&stage, &self.path)) {
            let _ = fs::remove_file(stage);
            return Err(e);
        }
        self.original = Some(text);
        self.saved = next.clone();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recorder_round_trip_and_rejection() {
        let prefs = Preferences {
            format: 1,
            mp4: [1, 0, 3, 1],
            gif: [2, 2, 1, 3],
            system: "synthetic=output".into(),
            preferred_mic: "Тест".into(),
            gain: [0, 1],
            cursor: 1,
            countdown: 2,
            pause: 0,
            stop: 0,
        };
        let text = prefs.encode().unwrap();
        assert_eq!(Preferences::parse(&text), Some(prefs));
        for (original, bad) in [
            ("version=1", "version=2"),
            ("mp4=1", "mp4=2"),
            ("gif=2", "gif=3"),
            ("gain=0,1", "gain=4,1"),
            ("stop=0", "stop=5"),
            ("countdown=2", "countdown=3"),
            ("Тест", "mic\0extra"),
            ("Тест", "mic\nconsent=true"),
            ("stop=0", "pause=0"),
        ] {
            assert!(Preferences::parse(&text.replace(original, bad)).is_none());
        }
        assert!(Preferences::parse(&text.replace("=0\n", "=2\n")).is_none());
        assert!(Preferences::parse(&format!("{text}stop=0\n")).is_none());
    }

    #[test]
    fn duplicate_shortcuts_retain_last_pair_and_independent_choices() {
        let saved = Preferences {
            pause: 1,
            stop: 2,
            ..Preferences::default()
        };
        let store = Store {
            path: PathBuf::new(),
            original: None,
            saved,
        };
        let mut draft = Preferences {
            pause: 4,
            stop: 4,
            format: 1,
            countdown: 2,
            ..Preferences::default()
        };
        assert!(draft.encode().is_err());
        assert!(store.restore_conflicting_shortcuts(&mut draft));
        assert_eq!((draft.pause, draft.stop), (1, 2));
        assert_eq!((draft.format, draft.countdown), (1, 2));
        assert_eq!(
            Preferences::parse(&draft.encode().unwrap()),
            Some(draft.clone())
        );
        for pair in [(0, 0), (0, 4), (3, 0), (2, 1)] {
            (draft.pause, draft.stop) = pair;
            assert!(!store.restore_conflicting_shortcuts(&mut draft));
            assert_eq!((draft.pause, draft.stop), pair);
        }
    }

    #[test]
    fn preserve_foreign_writes_and_damaged_settings() {
        let directory = std::env::temp_dir().join(format!(
            "kirizen-recorder-prefs-{}-{}",
            std::process::id(),
            std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos()
        ));
        let path = directory.join("recorder.ini");
        let mut a = Store::open(path.clone()).unwrap();
        let mut b = Store::open(path.clone()).unwrap();
        let mut next = a.preferences();
        a.save(&next).unwrap();
        assert!(!directory.exists());
        next.system = "fixture".into();
        a.save(&next).unwrap();
        assert_eq!(Store::open(path.clone()).unwrap().preferences(), next);
        next.countdown = 2;
        assert!(b.save(&next).is_err());
        let lock = path.with_extension("lock");
        let guard = OpenOptions::new()
            .write(true)
            .share_mode(0)
            .open(&lock)
            .unwrap();
        assert!(a.save(&next).is_err());
        drop(guard);
        a.save(&next).unwrap();
        for bytes in [vec![0xff], b"version=9\n".to_vec(), vec![b'x'; LIMIT + 1]] {
            fs::write(&path, &bytes).unwrap();
            assert!(Store::open(path.clone()).is_err());
            assert!(a.save(&Preferences::default()).is_err());
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
        fs::remove_file(path).unwrap();
        fs::remove_file(lock).unwrap();
        fs::remove_dir(directory).unwrap();
    }
}
