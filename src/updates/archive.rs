//! Strict readers for the two Kirizen package recipes. The caller verifies the
//! signed artifact before parsing and the signed file digests before staging.
//! Untrusted names are only compared, never used to open a path.
use flate2::{Crc, Decompress, FlushDecompress, Status};

const BAD: &str = "invalid release archive";
const FILE: usize = 32 * 1024 * 1024;
const TOTAL: usize = 2 * FILE;
type Payload<'a> = Vec<(&'a str, Vec<u8>)>;

fn flat(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 99
        && !name.starts_with('.')
        && !name.ends_with('.')
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

pub(super) fn unpack<'a>(
    bytes: &[u8],
    expected: &'a [&'a str],
    prefix: Option<&str>,
) -> Result<Payload<'a>, &'static str> {
    if bytes.is_empty()
        || bytes.len() > FILE
        || !(1..=32).contains(&expected.len())
        || expected.iter().enumerate().any(|(i, name)| {
            !flat(name) || expected[..i].iter().any(|s| s.eq_ignore_ascii_case(name))
        })
    {
        return Err(BAD);
    }
    let mut files = vec![None; expected.len()];
    match prefix {
        None => zip(bytes, expected, &mut files)?,
        #[cfg(target_os = "linux")]
        Some(root) if flat(root) => tar(&xz(bytes)?, root, expected, &mut files)?,
        Some(_) => return Err(BAD),
    }
    expected
        .iter()
        .zip(files)
        .map(|(&name, value)| Ok((name, value.ok_or(BAD)?)))
        .collect()
}

fn take<'a>(input: &mut &'a [u8], n: usize) -> Result<&'a [u8], &'static str> {
    let (part, rest) = input.split_at_checked(n).ok_or(BAD)?;
    *input = rest;
    Ok(part)
}

fn slot(name: &[u8], expected: &[&str], files: &[Option<Vec<u8>>]) -> Result<usize, &'static str> {
    expected
        .iter()
        .position(|s| s.as_bytes() == name)
        .filter(|&i| files[i].is_none())
        .ok_or(BAD)
}

// Offsets are constants in previously length-checked fixed headers.
fn word(h: &[u8], at: usize) -> usize {
    u16::from_le_bytes([h[at], h[at + 1]]) as usize
}

fn long(h: &[u8], at: usize) -> usize {
    word(h, at) | word(h, at + 2) << 16
}

fn zip(bytes: &[u8], expected: &[&str], files: &mut [Option<Vec<u8>>]) -> Result<(), &'static str> {
    let (body, end) = bytes.split_at(bytes.len().checked_sub(22).ok_or(BAD)?);
    if end[..8] != *b"PK\x05\x06\0\0\0\0"
        || word(end, 20) != 0
        || word(end, 8) != files.len()
        || word(end, 10) != files.len()
    {
        return Err(BAD);
    }
    let (mut local, mut table) = body.split_at_checked(long(end, 16)).ok_or(BAD)?;
    if table.len() != long(end, 12) {
        return Err(BAD);
    }
    let mut remaining = TOTAL;
    for _ in 0..files.len() {
        let entry = take(&mut table, 46)?;
        let attr = long(entry, 38);
        // Single disk, no extras, encryption, descriptor, comment, link or ZIP64.
        if entry[..4] != *b"PK\x01\x02"
            || word(entry, 6) > 20
            || word(entry, 8) != 0
            || entry[30..36] != [0; 6]
            || !matches!((attr >> 16) & 0o170000, 0 | 0o100000)
            || attr & 0x410 != 0
            || long(entry, 42) != body.len() - local.len() - long(end, 12)
        {
            return Err(BAD);
        }
        let name = take(&mut table, word(entry, 28))?;
        let i = slot(name, expected, files)?;
        let header = take(&mut local, 30)?;
        if header[..4] != *b"PK\x03\x04"
            || header[4..30] != entry[6..32]
            || take(&mut local, name.len())? != name
        {
            return Err(BAD);
        }
        let raw = take(&mut local, long(entry, 20))?;
        let size = long(entry, 24);
        remaining = remaining.checked_sub(size).ok_or(BAD)?;
        if size > FILE || (name == b"kirizen.portable" && size != 0) {
            return Err(BAD);
        }
        let value = match word(entry, 10) {
            0 if raw.len() == size => raw.to_vec(),
            8 => {
                let mut decoder = Decompress::new(false);
                let mut output = vec![0; size + 1];
                if decoder
                    .decompress(raw, &mut output, FlushDecompress::Finish)
                    .map_err(|_| BAD)?
                    != Status::StreamEnd
                    || decoder.total_in() != raw.len() as u64
                    || decoder.total_out() != size as u64
                {
                    return Err(BAD);
                }
                output.truncate(size);
                output
            }
            _ => return Err(BAD),
        };
        let mut crc = Crc::new();
        crc.update(&value);
        if crc.sum() as usize != long(entry, 16) {
            return Err(BAD);
        }
        files[i] = Some(value);
    }
    if !local.is_empty() || !table.is_empty() {
        return Err(BAD);
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn xz(bytes: &[u8]) -> Result<Vec<u8>, &'static str> {
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    // No files or names go to xz. Drain stdout concurrently with stdin so
    // neither pipe can stall behind a full buffer. Kill and reap on overflow.
    std::thread::scope(|scope| {
        let mut child = Command::new("/usr/bin/xz")
            .env_clear()
            .args([
                "-dc",
                "--format=xz",
                "--threads=1",
                "--memlimit-decompress=64MiB",
            ])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "missing system xz")?;
        let mut input = child.stdin.take().expect("piped stdin");
        let writer =
            std::thread::Builder::new().spawn_scoped(scope, move || input.write_all(bytes));
        let mut out = Vec::new();
        let result = child
            .stdout
            .take()
            .expect("piped stdout")
            .take(TOTAL as u64 + 1)
            .read_to_end(&mut out);
        if result.is_err() || out.len() > TOTAL || writer.is_err() {
            let _ = child.kill();
        }
        let status = child.wait().map_err(|_| BAD)?;
        if !status.success()
            || result.is_err()
            || out.len() > TOTAL
            || !matches!(writer.map(|w| w.join()), Ok(Ok(Ok(()))))
        {
            return Err(BAD);
        }
        Ok(out)
    })
}

#[cfg(any(test, target_os = "linux"))]
fn octal(field: &[u8]) -> Result<usize, &'static str> {
    let raw = std::str::from_utf8(field)
        .map_err(|_| BAD)?
        .trim_end_matches(['\0', ' ']);
    if raw.is_empty() || !raw.bytes().all(|c| matches!(c, b'0'..=b'7')) {
        return Err(BAD);
    }
    usize::from_str_radix(raw, 8).map_err(|_| BAD)
}

#[cfg(any(test, target_os = "linux"))]
fn tar(
    mut bytes: &[u8],
    root: &str,
    expected: &[&str],
    files: &mut [Option<Vec<u8>>],
) -> Result<(), &'static str> {
    let prefix = format!("{root}/");
    for index in 0..=expected.len() {
        let h = take(&mut bytes, 512)?;
        let sum = h[..148]
            .iter()
            .chain(&h[156..])
            .map(|b| *b as usize)
            .sum::<usize>();
        if octal(&h[148..156])? != sum + 8 * 32
            || !matches!(&h[257..265], b"ustar  \0" | b"ustar\x0000")
            || h[157..257].iter().chain(&h[345..]).any(|&v| v != 0)
            || octal(&h[100..108])? & !0o777 != 0
        {
            return Err(BAD);
        }
        let path = &h[..100];
        let end = path.iter().position(|&b| b == 0).ok_or(BAD)?;
        if path[end..].iter().any(|&v| v != 0) {
            return Err(BAD);
        }
        let name = path[..end].strip_prefix(prefix.as_bytes()).ok_or(BAD)?;
        let size = octal(&h[124..136])?;
        if index == 0 {
            if !name.is_empty() || h[156] != b'5' || size != 0 {
                return Err(BAD);
            }
            continue;
        }
        if size > FILE || h[156] != b'0' {
            return Err(BAD);
        }
        let i = slot(name, expected, files)?;
        files[i] = Some(take(&mut bytes, size)?.to_vec());
        if take(&mut bytes, (512 - size % 512) % 512)?
            .iter()
            .any(|&v| v != 0)
        {
            return Err(BAD);
        }
    }
    if bytes.len() < 1024 || !bytes.len().is_multiple_of(512) || bytes.iter().any(|&v| v != 0) {
        return Err(BAD);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one_zip(name: &str, data: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut compressor = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        compressor.write_all(data).unwrap();
        let raw = compressor.finish().unwrap();
        let mut crc = Crc::new();
        crc.update(data);
        let mut central = [0; 46];
        central[..4].copy_from_slice(b"PK\x01\x02");
        central[6] = 20;
        central[10] = 8;
        central[16..20].copy_from_slice(&crc.sum().to_le_bytes());
        central[20] = raw.len() as u8;
        central[24] = data.len() as u8;
        central[28] = name.len() as u8;
        let mut bytes = b"PK\x03\x04".to_vec();
        bytes.extend_from_slice(&central[6..32]);
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend(raw);
        let mut end = [0; 22];
        end[..4].copy_from_slice(b"PK\x05\x06");
        end[8] = 1;
        end[10] = 1;
        end[12] = (central.len() + name.len()) as u8;
        end[16] = bytes.len() as u8;
        bytes.extend(central);
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend(end);
        bytes
    }

    #[test]
    fn strictly_bounded_zip_members() {
        let marker = "kirizen.portable";
        assert!(unpack(&one_zip(marker, b""), &[marker], None).is_ok());
        assert!(unpack(&one_zip(marker, b"x"), &[marker], None).is_err());
        let bytes = one_zip("a", b"sample");
        assert_eq!(unpack(&bytes, &["a"], None).unwrap()[0].1, b"sample");
        for n in 0..bytes.len() {
            assert!(unpack(&bytes[..n], &["a"], None).is_err());
        }
        assert!(unpack(&bytes, &["b"], None).is_err());
        assert!(unpack(&bytes, &["a", "A"], None).is_err());
        let central = bytes.len() - 22 - 47;
        for (offset, mask) in [(30, 1), (central + 41, 0xa0), (central + 42, 1)] {
            let mut bad = bytes.clone();
            bad[offset] ^= mask;
            assert!(unpack(&bad, &["a"], None).is_err());
        }
        for (offset, mask) in [(14, 1), (22, 1), (25, 4)] {
            let mut bad = bytes.clone();
            bad[offset] ^= mask;
            bad[central + offset + 2] ^= mask;
            assert!(unpack(&bad, &["a"], None).is_err());
        }
    }

    fn header(path: &str, kind: u8) -> [u8; 512] {
        let mut h = [0; 512];
        h[..path.len()].copy_from_slice(path.as_bytes());
        h[100..108].copy_from_slice(b"0000755\0");
        h[124..136].copy_from_slice(b"00000000000\0");
        h[156] = kind;
        h[257..265].copy_from_slice(b"ustar  \0");
        let sum = h.iter().map(|&v| v as u32).sum::<u32>() + 8 * 32;
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        h
    }

    #[test]
    fn tar_requires_exact_tree_and_regular_files() {
        for (path, kind, good) in [
            ("pkg/bin", b'0', true),
            ("pkg/../bin", b'0', false),
            ("/pkg/bin", b'0', false),
            ("pkg/bin", b'1', false),
            ("pkg/bin", b'2', false),
            ("pkg/bin", b'x', false),
        ] {
            let mut bytes = header("pkg/", b'5').to_vec();
            bytes.extend(header(path, kind));
            bytes.resize(2048, 0);
            assert_eq!(tar(&bytes, "pkg", &["bin"], &mut [None]).is_ok(), good);
            bytes[1024] = 1;
            assert!(tar(&bytes, "pkg", &["bin"], &mut [None]).is_err());
            bytes[1024..1536].copy_from_slice(&header(path, kind));
            bytes.resize(2560, 0);
            assert!(tar(&bytes, "pkg", &["bin", "doc"], &mut [None, None]).is_err());
        }
    }
}
