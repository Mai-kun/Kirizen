//! UTC filename stems only. The output publisher owns all collision checks.
pub const DEFAULT: &str = "Kirizen-{date}-{time}";

pub fn valid(template: &str) -> bool {
    if template == DEFAULT {
        return true;
    }
    stem(
        template,
        "20000101",
        "000000-000Z",
        32767,
        32767,
        "desktop",
        999,
    )
    .is_some()
}

pub fn stem(
    template: &str,
    date: &str,
    time: &str,
    w: u32,
    h: u32,
    mode: &str,
    seq: u16,
) -> Option<String> {
    if template.len() > 320 || template.trim() != template {
        return None;
    }
    let mut name = String::new();
    let mut rest = template;
    while let Some((before, tail)) = rest.split_once('{') {
        name.push_str(before);
        let (key, after) = tail.split_once('}')?;
        match key {
            "date" => name.push_str(date),
            "time" => name.push_str(time),
            "mode" => name.push_str(mode),
            "width" => name.push_str(&w.to_string()),
            "height" => name.push_str(&h.to_string()),
            "seq" => name.push_str(&format!("{seq:03}")),
            _ => return None,
        }
        rest = after;
    }
    name.push_str(rest);
    if name.is_empty()
        || name.ends_with(['.', ' '])
        || name.encode_utf16().count() > 128
        || name
            .chars()
            .any(|c| c.is_control() || r#"\/:*?"<>|{}"#.contains(c))
    {
        return None;
    }
    let root = name.split('.').next()?.trim().to_ascii_uppercase();
    if root.is_empty()
        || matches!(
            root.as_str(),
            "CON" | "PRN" | "NUL" | "AUX" | "CONIN$" | "CONOUT$"
        )
        || ["COM", "LPT"].iter().any(|s| {
            root.strip_prefix(s)
                .is_some_and(|tail| tail.chars().count() == 1 && "0123456789¹²³".contains(tail))
        })
    {
        return None;
    }
    Some(name)
}

#[test]
fn bounded_component() {
    assert_eq!(
        stem(
            "Снимок {date}-{time}-{width}x{height}-{mode}-{seq}",
            "20261217",
            "120000",
            10,
            8,
            "region",
            3
        )
        .unwrap(),
        "Снимок 20261217-120000-10x8-region-003"
    );
    for name in [
        "",
        "..",
        "x\\a",
        "/",
        "NUL.backup",
        "con ",
        "lPt¹",
        "com7",
        "{evil}",
        "{date}}",
        "bad:",
        "file.",
        "a\nb",
    ] {
        assert!(!valid(name), "{name}")
    }
    assert!(!valid(&"X".repeat(129)));
    assert!(stem("COM{width}", "", "", 1, 10, "region", 1).is_none());
}
