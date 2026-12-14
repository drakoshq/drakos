//! App preferences: appearance, shortcuts and startup. Not secret, and needed
//! before unlock, so they live in a plain `prefs.json` outside the vault.
//!
//! Loading never fails: each field is checked on its own and a bad one falls
//! back to its default without discarding the rest.

use std::collections::BTreeMap;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SchemePref {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSize {
    Small,
    #[default]
    Default,
    Large,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutId {
    OpenDrakos,
    GlobalSearch,
    Search,
    AddSecrets,
    Lock,
    Settings,
}

impl ShortcutId {
    /// Global shortcuts may be turned off; in-app ones always have a combo.
    pub fn is_global(self) -> bool {
        matches!(self, ShortcutId::OpenDrakos | ShortcutId::GlobalSearch)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub accent: String,
    pub tint: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Prefs {
    pub version: u32,
    pub scheme: SchemePref,
    pub theme: String,
    pub custom_themes: Vec<CustomTheme>,
    pub contrast: u8,
    pub text_size: TextSize,
    pub shortcuts: BTreeMap<ShortcutId, Option<String>>,
    pub start_at_login: bool,
    pub keep_running: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs {
            version: 1,
            scheme: SchemePref::System,
            theme: "drakos".into(),
            custom_themes: Vec::new(),
            contrast: 100,
            text_size: TextSize::Default,
            shortcuts: BTreeMap::new(),
            start_at_login: true,
            keep_running: true,
        }
    }
}

/// Why a global shortcut isn't active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ShortcutError {
    Taken,
    Wayland,
}

/// What the UI gets back: the saved preferences and any shortcut problems.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefsView {
    pub prefs: Prefs,
    pub shortcut_errors: BTreeMap<ShortcutId, ShortcutError>,
}

/// Built-in theme ids, in display order.
pub const BUILTIN_THEMES: [&str; 6] = ["drakos", "jade", "tide", "cinder", "rose", "sand"];
pub const MAX_CUSTOM_THEMES: usize = 20;
const MAX_FILE: u64 = 256 * 1024;

type Obj = serde_json::Map<String, serde_json::Value>;

/// Read and check one field; `None` when it is missing or invalid.
fn field<T: serde::de::DeserializeOwned>(
    obj: &Obj,
    name: &str,
    ok: impl Fn(&T) -> bool,
) -> Option<T> {
    let v = serde_json::from_value::<T>(obj.get(name)?.clone()).ok()?;
    ok(&v).then_some(v)
}

/// Read preferences. A missing, oversized or unreadable file gives defaults;
/// a file that isn't a JSON object is renamed to `prefs.bad.json`.
pub fn load(path: &Path) -> Prefs {
    let d = Prefs::default();
    match std::fs::metadata(path) {
        Ok(m) if m.len() <= MAX_FILE => {}
        _ => return d,
    }
    let Ok(text) = std::fs::read_to_string(path) else {
        return d;
    };
    let obj = match serde_json::from_str::<serde_json::Value>(&text) {
        Ok(serde_json::Value::Object(o)) => o,
        _ => {
            let _ = std::fs::rename(path, path.with_file_name("prefs.bad.json"));
            return d;
        }
    };
    let custom_themes = clean_themes(obj.get("customThemes"));
    let theme =
        field(&obj, "theme", |t: &String| theme_exists(t, &custom_themes)).unwrap_or(d.theme);
    Prefs {
        version: 1,
        scheme: field(&obj, "scheme", |_| true).unwrap_or(d.scheme),
        theme,
        custom_themes,
        contrast: field(&obj, "contrast", |c: &u8| (50..=150).contains(c)).unwrap_or(d.contrast),
        text_size: field(&obj, "textSize", |_| true).unwrap_or(d.text_size),
        shortcuts: clean_shortcuts(obj.get("shortcuts")),
        start_at_login: field(&obj, "startAtLogin", |_| true).unwrap_or(d.start_at_login),
        keep_running: field(&obj, "keepRunning", |_| true).unwrap_or(d.keep_running),
    }
}

fn clean_themes(v: Option<&serde_json::Value>) -> Vec<CustomTheme> {
    let mut out: Vec<CustomTheme> = Vec::new();
    for item in v.and_then(|v| v.as_array()).into_iter().flatten() {
        let Ok(t) = serde_json::from_value::<CustomTheme>(item.clone()) else {
            continue;
        };
        if out.len() < MAX_CUSTOM_THEMES && theme_ok(&t, &out) {
            out.push(t);
        }
    }
    out
}

fn clean_shortcuts(v: Option<&serde_json::Value>) -> BTreeMap<ShortcutId, Option<String>> {
    let mut out = BTreeMap::new();
    for (k, v) in v.and_then(|v| v.as_object()).into_iter().flatten() {
        let Ok(id) = serde_json::from_value::<ShortcutId>(serde_json::Value::String(k.clone()))
        else {
            continue;
        };
        let Ok(combo) = serde_json::from_value::<Option<String>>(v.clone()) else {
            continue;
        };
        if shortcut_ok(id, combo.as_deref()) {
            out.insert(id, combo);
        }
    }
    out
}

fn theme_ok(t: &CustomTheme, earlier: &[CustomTheme]) -> bool {
    let name = t.name.trim();
    let id_ok = t.id.len() == 8 && t.id.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let name_ok = name == t.name
        && (1..=32).contains(&name.chars().count())
        && !name.chars().any(char::is_control)
        && !BUILTIN_THEMES.iter().any(|b| b.eq_ignore_ascii_case(name));
    let unique = earlier
        .iter()
        .all(|e| e.id != t.id && !e.name.eq_ignore_ascii_case(name));
    id_ok && name_ok && unique && hex_ok(&t.accent) && t.tint <= 100
}

fn hex_ok(s: &str) -> bool {
    s.len() == 7
        && s.starts_with('#')
        && s[1..]
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn theme_exists(id: &str, custom: &[CustomTheme]) -> bool {
    BUILTIN_THEMES.contains(&id)
        || id
            .strip_prefix("custom:")
            .is_some_and(|c| custom.iter().any(|t| t.id == c))
}

fn shortcut_ok(id: ShortcutId, combo: Option<&str>) -> bool {
    match combo {
        None => id.is_global(),
        Some(c) => combo_ok(c),
    }
}

/// `(Mod|Alt|Shift)(+…)*+KEY`, with Mod or Alt present and each modifier once.
pub fn combo_ok(combo: &str) -> bool {
    let parts: Vec<&str> = combo.split('+').collect();
    let Some((key, mods)) = parts.split_last() else {
        return false;
    };
    let mods_ok = mods.iter().all(|m| matches!(*m, "Mod" | "Alt" | "Shift"))
        && mods.iter().enumerate().all(|(i, m)| !mods[..i].contains(m))
        && mods.iter().any(|m| matches!(*m, "Mod" | "Alt"));
    let key_ok = matches!(*key, "Space" | "Comma" | "Period" | "Slash")
        || (key.len() == 1
            && key
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()))
        || key
            .strip_prefix('F')
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=12).contains(&n));
    mods_ok && key_ok
}

/// `load`, and on the very first run write the defaults so "first run" happens once.
/// A file set aside as `prefs.bad.json` means Drakos ran here before: recovering
/// from it isn't a first run.
pub fn load_or_init(path: &Path) -> (Prefs, bool) {
    if path.exists() {
        return (load(path), false);
    }
    let first = !path.with_file_name("prefs.bad.json").exists();
    let p = Prefs::default();
    let _ = save(path, &p);
    (p, first)
}

/// Strict check for preferences sent by the UI. Nothing is silently fixed.
pub fn validate(p: &Prefs) -> bool {
    // The count first: a huge list is refused before any per-theme work.
    if p.custom_themes.len() > MAX_CUSTOM_THEMES {
        return false;
    }
    let mut seen: Vec<CustomTheme> = Vec::new();
    for t in &p.custom_themes {
        if !theme_ok(t, &seen) {
            return false;
        }
        seen.push(t.clone());
    }
    p.version == 1
        && p.custom_themes.len() <= MAX_CUSTOM_THEMES
        && theme_exists(&p.theme, &p.custom_themes)
        && (50..=150).contains(&p.contrast)
        && p.shortcuts
            .iter()
            .all(|(id, c)| shortcut_ok(*id, c.as_deref()))
}

/// The exported theme file (same text as the UI's `themeFileText`).
pub fn theme_file_text(t: &CustomTheme) -> String {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct ThemeFile<'a> {
        drakos_theme: u8,
        name: &'a str,
        accent: &'a str,
        tint: u8,
    }
    let file = ThemeFile {
        drakos_theme: 1,
        name: &t.name,
        accent: &t.accent,
        tint: t.tint,
    };
    serde_json::to_string_pretty(&file).unwrap_or_default()
}

/// Write atomically: a temporary file, then a rename over the old one.
pub fn save(path: &Path, prefs: &Prefs) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_file_name("prefs.json.tmp");
    let json = serde_json::to_vec_pretty(prefs).map_err(io::Error::other)?;
    std::fs::write(&tmp, json)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn dir() -> tempfile::TempDir {
        tempfile::tempdir().unwrap()
    }

    fn theme(id: &str, name: &str, accent: &str) -> CustomTheme {
        CustomTheme {
            id: id.into(),
            name: name.into(),
            accent: accent.into(),
            tint: 50,
        }
    }

    #[test]
    fn missing_file_gives_defaults() {
        let d = dir();
        let p = load(&d.path().join("prefs.json"));
        assert_eq!(p, Prefs::default());
        assert_eq!(p.scheme, SchemePref::System);
        assert_eq!(p.theme, "drakos");
        assert_eq!(p.contrast, 100);
        assert!(p.start_at_login && p.keep_running);
    }

    #[test]
    fn round_trips() {
        let d = dir();
        let path = d.path().join("prefs.json");
        let mut p = Prefs {
            scheme: SchemePref::Light,
            contrast: 135,
            text_size: TextSize::Large,
            keep_running: false,
            ..Prefs::default()
        };
        p.custom_themes.push(theme("0a1b2c3d", "Moss", "#3f8f4a"));
        p.theme = "custom:0a1b2c3d".into();
        p.shortcuts.insert(ShortcutId::Search, Some("Mod+J".into()));
        p.shortcuts.insert(ShortcutId::OpenDrakos, None);
        save(&path, &p).unwrap();
        assert_eq!(load(&path), p);
    }

    #[test]
    fn bad_fields_fall_back_individually() {
        let d = dir();
        let path = d.path().join("prefs.json");
        fs::write(
            &path,
            r#"{"scheme":"neon","contrast":400,"keepRunning":false,"textSize":"large"}"#,
        )
        .unwrap();
        let p = load(&path);
        assert_eq!(p.scheme, SchemePref::System);
        assert_eq!(p.contrast, 100);
        assert!(!p.keep_running);
        assert_eq!(p.text_size, TextSize::Large);
    }

    #[test]
    fn unknown_theme_falls_back() {
        let d = dir();
        let path = d.path().join("prefs.json");
        fs::write(&path, r#"{"theme":"custom:deadbeef"}"#).unwrap();
        assert_eq!(load(&path).theme, "drakos");
        fs::write(&path, r#"{"theme":"tide"}"#).unwrap();
        assert_eq!(load(&path).theme, "tide");
    }

    #[test]
    fn invalid_custom_themes_are_dropped() {
        let d = dir();
        let path = d.path().join("prefs.json");
        let mut list = vec![
            theme("00000001", "Red", "red"),
            theme("00000002", "", "#112233"),
            theme("00000003", &"x".repeat(33), "#112233"),
            theme("00000004", "Keep", "#112233"),
            theme("00000004", "Dup id", "#112233"),
            theme("XYZ", "Bad id", "#112233"),
            theme("00000005", "jade", "#112233"),
        ];
        for k in 0..25 {
            list.push(theme(&format!("1000{k:04x}"), &format!("T{k}"), "#445566"));
        }
        let json = serde_json::json!({ "customThemes": list });
        fs::write(&path, json.to_string()).unwrap();
        let p = load(&path);
        assert_eq!(p.custom_themes.len(), 20);
        assert_eq!(p.custom_themes[0].name, "Keep");
        assert!(p.custom_themes.iter().all(|t| t.name != "jade"));
    }

    #[test]
    fn non_json_is_set_aside() {
        let d = dir();
        let path = d.path().join("prefs.json");
        fs::write(&path, "{oops").unwrap();
        assert_eq!(load(&path), Prefs::default());
        assert!(d.path().join("prefs.bad.json").exists());
        assert!(!path.exists());
    }

    #[test]
    fn oversized_file_is_ignored() {
        let d = dir();
        let path = d.path().join("prefs.json");
        let big = format!(r#"{{"scheme":"light","pad":"{}"}}"#, "x".repeat(300 * 1024));
        fs::write(&path, big).unwrap();
        assert_eq!(load(&path), Prefs::default());
    }

    #[test]
    fn save_is_atomic() {
        let d = dir();
        let path = d.path().join("sub").join("prefs.json");
        save(&path, &Prefs::default()).unwrap();
        save(&path, &Prefs::default()).unwrap();
        assert!(path.exists());
        assert!(!d.path().join("sub").join("prefs.json.tmp").exists());
    }

    #[test]
    fn shortcut_combo_validation() {
        let d = dir();
        let path = d.path().join("prefs.json");
        fs::write(
            &path,
            r#"{"shortcuts":{"search":"Mod+Shift+K","lock":"Hyper+K","settings":"K","addSecrets":"Mod+","openDrakos":null,"globalSearch":"Alt+F5","nope":"Mod+X"}}"#,
        )
        .unwrap();
        let p = load(&path);
        assert_eq!(
            p.shortcuts.get(&ShortcutId::Search),
            Some(&Some("Mod+Shift+K".into()))
        );
        assert_eq!(p.shortcuts.get(&ShortcutId::OpenDrakos), Some(&None));
        assert_eq!(
            p.shortcuts.get(&ShortcutId::GlobalSearch),
            Some(&Some("Alt+F5".into()))
        );
        assert!(!p.shortcuts.contains_key(&ShortcutId::Lock));
        assert!(!p.shortcuts.contains_key(&ShortcutId::Settings));
        assert!(!p.shortcuts.contains_key(&ShortcutId::AddSecrets));
    }

    #[test]
    fn in_app_shortcut_cannot_be_off() {
        let d = dir();
        let path = d.path().join("prefs.json");
        fs::write(&path, r#"{"shortcuts":{"search":null}}"#).unwrap();
        assert!(!load(&path).shortcuts.contains_key(&ShortcutId::Search));
    }

    #[test]
    fn first_load_writes_the_file_once() {
        let d = dir();
        let path = d.path().join("prefs.json");
        let (p, first) = load_or_init(&path);
        assert!(first);
        assert_eq!(p, Prefs::default());
        assert!(path.exists());
        let (_, again) = load_or_init(&path);
        assert!(!again);
    }

    #[test]
    fn recovering_from_a_bad_file_is_not_a_first_run() {
        let d = dir();
        let path = d.path().join("prefs.json");
        std::fs::write(&path, "not json").unwrap();
        load(&path); // sets it aside as prefs.bad.json
        assert!(!path.exists());
        let (p, first) = load_or_init(&path);
        assert!(!first, "start at sign-in must not be turned back on");
        assert_eq!(p, Prefs::default());
    }

    #[test]
    fn theme_file_matches_ui_format() {
        // Same fixture as ui/tests/unit/themeFile.test.ts.
        let fixture = "{
  \"drakosTheme\": 1,
  \"name\": \"Moss\",
  \"accent\": \"#3f8f4a\",
  \"tint\": 40
}";
        let t = CustomTheme {
            id: "0a1b2c3d".into(),
            name: "Moss".into(),
            accent: "#3f8f4a".into(),
            tint: 40,
        };
        assert_eq!(theme_file_text(&t), fixture);
    }

    #[test]
    fn validate_accepts_defaults_and_rejects_bad_input() {
        assert!(validate(&Prefs::default()));
        let p = Prefs {
            contrast: 10,
            ..Prefs::default()
        };
        assert!(!validate(&p));
        let p = Prefs {
            theme: "custom:00000001".into(),
            ..Prefs::default()
        };
        assert!(!validate(&p));
    }
}
