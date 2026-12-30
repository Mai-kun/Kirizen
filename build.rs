//! Give each Windows executable the same icon group as Setup. Write the small
//! ordinal-only Win32 .res format directly so MSVC builds need no rc.exe on
//! PATH, additional build dependencies or generated files in the source tree.
use std::{env, fs, path::PathBuf};

fn resource(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    // DataSize, HeaderSize, ordinal type/name, DataVersion, MemoryFlags,
    // language-neutral LANGID, Version, Characteristics.
    out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    out.extend_from_slice(&32u32.to_le_bytes());
    for field in [0xffff, kind, 0xffff, id, 0, 0, 0, 0, 0, 0, 0, 0] {
        out.extend_from_slice(&field.to_le_bytes());
    }
    out.extend_from_slice(data);
    out.resize(out.len().next_multiple_of(4), 0);
}

// VERSIONINFO blocks store byte lengths, except for UTF-16 string values.
// The value and each child start at a DWORD boundary.
fn block(key: &str, text: bool, value: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let count = if text { value.len() / 2 } else { value.len() };
    let mut bytes = vec![0, 0];
    bytes.extend(u16::try_from(count).unwrap().to_le_bytes());
    bytes.extend(u16::from(text).to_le_bytes());
    bytes.extend(wide(key));
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes.extend(value);
    for child in children {
        bytes.resize(bytes.len().next_multiple_of(4), 0);
        bytes.extend(child);
    }
    let size = u16::try_from(bytes.len()).unwrap();
    bytes[..2].copy_from_slice(&size.to_le_bytes());
    bytes
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn version_info() -> Vec<u8> {
    let part = |value: &str| u32::from(value.parse::<u16>().unwrap());
    let high = part(env!("CARGO_PKG_VERSION_MAJOR")) << 16 | part(env!("CARGO_PKG_VERSION_MINOR"));
    let low = part(env!("CARGO_PKG_VERSION_PATCH")) << 16;
    let fixed: Vec<_> = [
        0xfeef04bd, 0x10000, high, low, high, low, 0x3f, 0, 0x40004, 1, 0, 0, 0,
    ]
    .into_iter()
    .flat_map(u32::to_le_bytes)
    .collect();
    let version = env!("CARGO_PKG_VERSION");
    let fields = [
        ("FileVersion", version),
        ("ProductVersion", version),
        ("ProductName", "Kirizen"),
        ("FileDescription", "Kirizen"),
        ("CompanyName", "Mai-kun"),
    ]
    .map(|(key, value)| block(key, true, &wide(value), &[]));
    let strings = block("040904B0", true, &[], &fields);
    let translation = block("Translation", false, &[9, 4, 176, 4], &[]);
    block(
        "VS_VERSION_INFO",
        false,
        &fixed,
        &[
            block("StringFileInfo", true, &[], &[strings]),
            block("VarFileInfo", true, &[], &[translation]),
        ],
    )
}

fn main() {
    println!("cargo::rerun-if-changed=packaging/kirizen.ico");
    if env::var_os("CARGO_CFG_WINDOWS").is_none() {
        return;
    }
    let ico = fs::read("packaging/kirizen.ico").unwrap();
    assert_eq!(&ico[..4], &[0, 0, 1, 0]);
    let count = u16::from_le_bytes([ico[4], ico[5]]);
    assert!(count > 0);
    let mut group = ico[..6].to_vec();
    let mut res = Vec::new();
    resource(&mut res, 0, 0, &[]); // Win32 signature
    for id in 1..=count {
        let start = 6 + usize::from(id - 1) * 16;
        let entry = &ico[start..start + 16];
        let bytes = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        resource(&mut res, 3, id, &ico[offset..offset + bytes]); // RT_ICON
        // GRPICONDIRENTRY substitutes an ordinal for the ICO byte offset.
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    resource(&mut res, 14, 1, &group); // RT_GROUP_ICON
    resource(&mut res, 16, 1, &version_info()); // RT_VERSION
    let path = PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("kirizen.res");
    fs::write(&path, res).unwrap();
    println!("cargo::rustc-link-arg={}", path.display());
}
