//! The Logins page's commands. Lists and details never carry a password or a
//! one-time-code key: the password reaches the webview only from `login_reveal`,
//! and copying (username, password, code) happens here, through the clipboard
//! worker, under the same rules as secrets.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use drakos_core::generate::{self, PasswordOptions};
use drakos_core::vault::{
    Actor, LoginDetail, LoginInput, LoginUrl, LoginsView, ModelError, OtpView, SearchLogin,
    SearchSecret, TotpChange,
};
use serde::{Deserialize, Serialize};
use tauri::State;
use zeroize::Zeroizing;

use crate::vault::{ClipState, Copied, SessionError, SessionState, score_with, with};

type Res<T> = Result<T, String>;

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The one-time code as the edit dialog sends it.
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum TotpIn {
    Keep,
    Remove,
    Set { key: String },
}

/// A login as the add and edit dialogs send it. `password: null` keeps the
/// current one (or none, when adding).
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginIn {
    title: String,
    urls: Vec<LoginUrl>,
    username: String,
    password: Option<String>,
    totp: TotpIn,
    notes: String,
    folder: Option<String>,
}

impl From<LoginIn> for LoginInput {
    fn from(i: LoginIn) -> Self {
        LoginInput {
            title: i.title,
            urls: i.urls,
            username: i.username,
            password: i.password.map(Zeroizing::new),
            totp: match i.totp {
                TotpIn::Keep => TotpChange::Keep,
                TotpIn::Remove => TotpChange::Remove,
                TotpIn::Set { key } => TotpChange::Set(Zeroizing::new(key)),
            },
            notes: i.notes,
            folder: i.folder,
        }
    }
}

#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LoginField {
    Username,
    Password,
    Otp,
}

#[derive(Serialize)]
pub struct SearchIndexView {
    secrets: Vec<SearchSecret>,
    logins: Vec<SearchLogin>,
}

#[tauri::command(async)]
pub fn logins(state: State<'_, SessionState>) -> Res<LoginsView> {
    with(&state, |s| Ok(s.vault()?.logins_view()))
}

#[tauri::command(async)]
pub fn login_detail(state: State<'_, SessionState>, id: String) -> Res<LoginDetail> {
    with(&state, |s| Ok(s.vault()?.login_detail(&id, now_secs())?))
}

/// The only way a login's password reaches the webview: the user pressed reveal.
#[tauri::command(async)]
pub fn login_reveal(state: State<'_, SessionState>, id: String) -> Res<String> {
    with(&state, |s| Ok(s.vault()?.login_password(&id)?.to_string()))
}

#[tauri::command(async)]
pub fn login_otp(state: State<'_, SessionState>, id: String) -> Res<OtpView> {
    with(&state, |s| Ok(s.vault()?.login_otp(&id, now_secs())?))
}

/// The value a copy puts on the clipboard.
pub fn field_value(
    v: &drakos_core::vault::Vault,
    id: &str,
    field: LoginField,
    now: u64,
) -> Result<Zeroizing<String>, SessionError> {
    Ok(match field {
        LoginField::Username => v.login_username(id)?,
        LoginField::Password => v.login_password(id)?,
        LoginField::Otp => Zeroizing::new(v.login_otp(id, now)?.code),
    })
}

#[tauri::command(async)]
pub fn copy_login(
    state: State<'_, SessionState>,
    clip: State<'_, ClipState>,
    id: String,
    field: LoginField,
) -> Res<Copied> {
    let (value, secs) = with(&state, |s| {
        let v = s.vault()?;
        Ok((
            field_value(v, &id, field, now_secs())?,
            v.settings().clipboard_clear_seconds,
        ))
    })?;
    if value.is_empty() {
        return Err(SessionError::Model(ModelError::NoValue).to_string());
    }
    clip.0
        .copy_secret(&value, Duration::from_secs(u64::from(secs)))
        .map_err(|_| SessionError::Clipboard.to_string())?;
    Ok(Copied {
        clears_in_seconds: secs,
    })
}

#[tauri::command(async)]
pub fn create_login(state: State<'_, SessionState>, login: LoginIn) -> Res<String> {
    with(&state, |s| {
        Ok(s.vault_mut()?
            .create_login(login.into(), Actor::You, &score_with)?)
    })
}

#[tauri::command(async)]
pub fn update_login(state: State<'_, SessionState>, id: String, login: LoginIn) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?
            .update_login(&id, login.into(), Actor::You, &score_with)?)
    })
}

#[tauri::command(async)]
pub fn delete_login(state: State<'_, SessionState>, id: String) -> Res<()> {
    with(&state, |s| Ok(s.vault_mut()?.delete_login(&id)?))
}

#[tauri::command(async)]
pub fn set_login_favorite(state: State<'_, SessionState>, id: String, favorite: bool) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?.set_login_favorite(&id, favorite)?)
    })
}

#[tauri::command(async)]
pub fn restore_login_password(state: State<'_, SessionState>, id: String, index: usize) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?
            .restore_login_password(&id, index, &score_with)?)
    })
}

#[tauri::command(async)]
pub fn generate_password(options: PasswordOptions) -> Res<String> {
    generate::generate(&options)
        .map(|p| p.to_string())
        .map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn create_login_folder(state: State<'_, SessionState>, name: String) -> Res<()> {
    with(&state, |s| Ok(s.vault_mut()?.create_login_folder(&name)?))
}

#[tauri::command(async)]
pub fn rename_login_folder(state: State<'_, SessionState>, name: String, to: String) -> Res<()> {
    with(&state, |s| {
        Ok(s.vault_mut()?.rename_login_folder(&name, &to)?)
    })
}

#[tauri::command(async)]
pub fn delete_login_folder(state: State<'_, SessionState>, name: String) -> Res<()> {
    with(&state, |s| Ok(s.vault_mut()?.delete_login_folder(&name)?))
}

/// Secrets and logins for the command palette: names, websites and usernames only.
#[tauri::command(async)]
pub fn search_index(state: State<'_, SessionState>) -> Res<SearchIndexView> {
    with(&state, |s| {
        let v = s.vault()?;
        Ok(SearchIndexView {
            secrets: v.search_index(),
            logins: v.login_search_index(),
        })
    })
}

/// Only a web address the vault stored, and only http(s): never something the
/// webview made up, never a file or a program.
pub fn openable(url: &str) -> bool {
    let lower = url.to_ascii_lowercase();
    (lower.starts_with("https://") || lower.starts_with("http://"))
        && url.bytes().all(|b| b.is_ascii_graphic())
        && !url.contains(['"', '\'', '`', '\\', '<', '>'])
}

#[tauri::command(async)]
pub fn open_login_url(state: State<'_, SessionState>, id: String, index: usize) -> Res<()> {
    let url = with(&state, |s| Ok(s.vault()?.login_url(&id, index)?))?;
    if !openable(&url) {
        return Err(SessionError::Model(ModelError::BadUrl).to_string());
    }
    open_in_browser(&url).map_err(|_| "Couldn't open the browser".to_string())
}

/// Runs off the main thread (the command is async).
fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut cmd = std::process::Command::new("explorer");
    #[cfg(target_os = "macos")]
    let mut cmd = std::process::Command::new("open");
    #[cfg(not(any(windows, target_os = "macos")))]
    let mut cmd = std::process::Command::new("xdg-open");
    let mut child = cmd.arg(url).spawn()?;
    let status = child.wait()?;
    // Explorer exits 1 even when it opened the page: there, only starting
    // counts. `open` and `xdg-open` report a failure to open by exit status.
    if cfg!(windows) || status.success() {
        Ok(())
    } else {
        Err(std::io::Error::other("couldn't open the browser"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use drakos_core::crypto::KdfParams;
    use drakos_core::vault::Vault;

    fn vault() -> (tempfile::TempDir, Vault) {
        let dir = tempfile::tempdir().unwrap();
        let (v, _) = Vault::create(
            &dir.path().join("vault.drakos"),
            "orbit-velvet-lantern-crisp",
            KdfParams::FLOOR,
        )
        .unwrap();
        (dir, v)
    }

    fn login_in(json: serde_json::Value) -> LoginIn {
        serde_json::from_value(json).unwrap()
    }

    #[test]
    fn the_dialogs_json_makes_a_login() {
        let (_d, mut v) = vault();
        let input = login_in(serde_json::json!({
            "title": "GitHub",
            "urls": [{"url": "github.com", "rule": "domain"}],
            "username": "devuser",
            "password": "Xq7!mR2#vL9@pT4z",
            "totp": {"kind": "set", "key": "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ"}, // gitleaks:allow (RFC 6238 test seed, not a secret)
            "notes": "",
            "folder": null,
        }));
        let id = v
            .create_login(input.into(), Actor::You, &score_with)
            .unwrap();
        let d = v.login_detail(&id, 59).unwrap();
        assert!(d.has_password && !d.summary.weak);
        assert_eq!(
            &*field_value(&v, &id, LoginField::Otp, 59).unwrap(),
            "287082"
        );
        assert_eq!(
            &*field_value(&v, &id, LoginField::Username, 0).unwrap(),
            "devuser"
        );
        assert_eq!(
            &*field_value(&v, &id, LoginField::Password, 0).unwrap(),
            "Xq7!mR2#vL9@pT4z"
        );
        // Edit: null keeps the password, "remove" drops the code.
        let edit = login_in(serde_json::json!({
            "title": "GitHub", "urls": [], "username": "devuser", "password": null,
            "totp": {"kind": "remove"}, "notes": "", "folder": null,
        }));
        v.update_login(&id, edit.into(), Actor::You, &score_with)
            .unwrap();
        assert_eq!(
            &*field_value(&v, &id, LoginField::Password, 0).unwrap(),
            "Xq7!mR2#vL9@pT4z"
        );
        assert!(field_value(&v, &id, LoginField::Otp, 0).is_err());
        let keep: LoginIn = login_in(serde_json::json!({
            "title": "t", "urls": [], "username": "", "password": null,
            "totp": {"kind": "keep"}, "notes": "", "folder": null,
        }));
        assert!(matches!(keep.totp, TotpIn::Keep));
    }

    #[test]
    fn weak_uses_the_real_scorer_and_the_logins_words() {
        let (_d, mut v) = vault();
        let mk = |title: &str, user: &str, pw: &str| LoginInput {
            title: title.into(),
            urls: vec![],
            username: user.into(),
            password: Some(Zeroizing::new(pw.into())),
            totp: TotpChange::Keep,
            notes: String::new(),
            folder: None,
        };
        v.create_login(mk("Forum", "dev", "password1"), Actor::You, &score_with)
            .unwrap();
        v.create_login(
            mk("Bank", "dev", "Xq7!mR2#vL9@pT4z"),
            Actor::You,
            &score_with,
        )
        .unwrap();
        assert_eq!(v.logins_view().counts.weak, 1);
        // Strong alone, but not when it's the login's own username.
        assert!(score_with("tR7$kW2qLm9v", &[]) >= 3);
        assert!(score_with("tR7$kW2qLm9v", &["Bank", "tR7$kW2qLm9v", ""]) < 3);
    }

    #[test]
    fn generator_options_from_the_dialog() {
        let o: PasswordOptions = serde_json::from_value(serde_json::json!({
            "length": 24, "lowercase": true, "uppercase": false, "digits": true, "symbols": false
        }))
        .unwrap();
        let p = generate_password(o).unwrap();
        assert_eq!(p.len(), 24);
        assert!(
            p.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        );
        let none = PasswordOptions {
            length: 20,
            lowercase: false,
            uppercase: false,
            digits: false,
            symbols: false,
        };
        assert_eq!(
            generate_password(none).unwrap_err(),
            "Pick at least one kind of character"
        );
    }

    #[test]
    fn only_web_addresses_open() {
        assert!(openable("https://github.com/login"));
        assert!(openable("http://localhost:3000"));
        for bad in [
            "file:///C:/Windows/System32/calc.exe",
            "javascript:alert(1)",
            "https://x.com/\" & calc",
            "https://x.com/ a",
            "ms-settings:",
            "C:\\Windows\\notepad.exe",
        ] {
            assert!(!openable(bad), "{bad}");
        }
    }

    #[test]
    fn copy_field_names_match_the_ui() {
        for (s, f) in [
            ("\"username\"", "Username"),
            ("\"password\"", "Password"),
            ("\"otp\"", "Otp"),
        ] {
            let got: LoginField = serde_json::from_str(s).unwrap();
            assert_eq!(format!("{got:?}"), f);
        }
    }
}
