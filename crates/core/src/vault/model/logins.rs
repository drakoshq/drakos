//! Logins (the password-manager half) and their folders.
//!
//! A login's password and one-time-code key never appear in a view: the list
//! and the detail carry only what the screen shows. The password leaves through
//! `login_password` (reveal and copy), the code through `login_otp`.

use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use super::{
    Actor, ModelError, RecordRef, SecretValue, Vault, check_value, hex_id, hex_opt, now_iso,
    project_name, put,
};
use crate::crypto;
use crate::totp::Totp;
use crate::vault::store::{Change, RowId};

const MAX_TITLE: usize = 64;
const MAX_USERNAME: usize = 256;
const MAX_NOTES: usize = 10_000;
const MAX_URL: usize = 2048;
pub const MAX_URLS: usize = 16;
/// A password scoring below this (zxcvbn 0–4) is weak: the bar the create-vault
/// screen sets for the master password.
pub const STRONG_SCORE: u8 = 3;

/// The password-strength scorer: (password, words from the login) → 0–4.
pub type Scorer<'a> = &'a dyn Fn(&str, &[&str]) -> u8;

/// How a website matches a page, for autofill (a later step).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MatchRule {
    /// The page's registrable domain equals this one (github.com covers gist.github.com).
    #[default]
    Domain,
    /// The page's host equals this one exactly.
    Host,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LoginUrl {
    pub url: String,
    #[serde(default)]
    pub rule: MatchRule,
}

/// What the edit leaves to the one-time code.
pub enum TotpChange {
    Keep,
    Remove,
    /// A base32 setup key or an `otpauth://` link.
    Set(Zeroizing<String>),
}

/// A login as the add and edit dialogs send it. `password: None` keeps the
/// current one (or none, when adding); an empty one counts as none.
pub struct LoginInput {
    pub title: String,
    pub urls: Vec<LoginUrl>,
    pub username: String,
    pub password: Option<Zeroizing<String>>,
    pub totp: TotpChange,
    pub notes: String,
    pub folder: Option<String>,
}

// ---- Views ----------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginSummary {
    pub id: String,
    pub title: String,
    pub username: String,
    pub host: String,
    pub tile: String,
    pub favorite: bool,
    pub weak: bool,
    pub folder: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginCounts {
    pub all: usize,
    pub favorites: usize,
    pub weak: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FolderCount {
    pub name: String,
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LoginsView {
    pub logins: Vec<LoginSummary>,
    pub counts: LoginCounts,
    pub folders: Vec<FolderCount>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtpView {
    pub code: String,
    pub period: u32,
    pub seconds_left: u32,
}

/// One stored password, newest first in the detail.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PasswordVersion {
    pub index: usize,
    pub at: String,
    pub by: Actor,
    pub current: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoginDetail {
    #[serde(flatten)]
    pub summary: LoginSummary,
    pub urls: Vec<LoginUrl>,
    pub has_password: bool,
    pub otp: Option<OtpView>,
    pub notes: String,
    pub updated_at: String,
    pub history: Vec<PasswordVersion>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchLogin {
    pub id: String,
    pub title: String,
    pub host: String,
    pub username: String,
}

// ---- Records ----------------------------------------------------------------

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct PasswordRec {
    value: SecretValue,
    at: String,
    by: Actor,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct LoginRec {
    #[serde(with = "hex_id")]
    pub(super) id: RowId,
    title: String,
    urls: Vec<LoginUrl>,
    username: String,
    /// Every password it has had, newest last.
    passwords: Vec<PasswordRec>,
    /// The current password's strength (0–4), scored when saved.
    score: u8,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    totp: Option<Totp>,
    notes: String,
    #[serde(with = "hex_opt")]
    folder: Option<RowId>,
    favorite: bool,
    created_at: String,
    updated_at: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct FolderRec {
    #[serde(with = "hex_id")]
    pub(super) id: RowId,
    name: String,
    created_at: String,
}

impl LoginRec {
    fn host(&self) -> String {
        self.urls
            .first()
            .and_then(|u| split_url(&u.url).map(|p| p.host))
            .unwrap_or_default()
    }

    fn current(&self) -> Option<&PasswordRec> {
        self.passwords.last()
    }

    fn weak(&self) -> bool {
        self.current().is_some() && self.score < STRONG_SCORE
    }

    fn rescore(&mut self, score: Scorer<'_>) {
        let host = self.host();
        let inputs = [self.title.as_str(), self.username.as_str(), host.as_str()];
        self.score = match self.current() {
            Some(p) => score(&p.value.0, &inputs),
            None => 0,
        };
    }
}

// ---- Validation -------------------------------------------------------------

struct UrlParts {
    host: String,
}

/// Scheme, host and the rest of a stored (already normalised) URL.
fn split_url(url: &str) -> Option<UrlParts> {
    let (_, rest) = url.split_once("://")?;
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let auth = &rest[..end];
    let host = match auth.rsplit_once(':') {
        Some((h, _)) => h,
        None => auth,
    };
    Some(UrlParts {
        host: host.to_string(),
    })
}

fn valid_label(l: &str) -> bool {
    !l.is_empty()
        && l.len() <= 63
        && !l.starts_with('-')
        && !l.ends_with('-')
        && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// `github.com/login` → `https://github.com/login`. http(s) only, an ASCII
/// host, no user-info (the `https://github.com@evil.com` trick), no IPv6.
fn normalize_url(raw: &str) -> Result<String, ModelError> {
    let raw = raw.trim();
    if raw.len() > MAX_URL || raw.bytes().any(|b| !b.is_ascii_graphic()) {
        return Err(ModelError::BadUrl);
    }
    // Only the part before any path, query or fragment can hold a scheme:
    // `example.com/accounts:user` has a colon in its path.
    let head = &raw[..raw.find(['/', '?', '#']).unwrap_or(raw.len())];
    let (scheme, rest) = match raw.split_once("://") {
        Some((s, r)) if !s.contains(['/', '?', '#']) => (s.to_ascii_lowercase(), r),
        _ if head.contains(':') && !head.split(':').nth(1).is_some_and(starts_with_digit) => {
            // "javascript:…", "mailto:…": a scheme without "//".
            return Err(ModelError::BadUrl);
        }
        _ => ("https".to_string(), raw),
    };
    if scheme != "https" && scheme != "http" {
        return Err(ModelError::BadUrl);
    }
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (auth, tail) = rest.split_at(end);
    if auth.contains(['@', '[', ']']) {
        return Err(ModelError::BadUrl);
    }
    let (host, port) = match auth.split_once(':') {
        Some((h, p)) => {
            let n: u32 = p.parse().map_err(|_| ModelError::BadUrl)?;
            if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) || !(1..=65_535).contains(&n)
            {
                return Err(ModelError::BadUrl);
            }
            (h, Some(n))
        }
        None => (auth, None),
    };
    let host = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    if host.is_empty() || host.len() > 253 || !host.split('.').all(valid_label) {
        return Err(ModelError::BadUrl);
    }
    let port = port.map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!("{scheme}://{host}{port}{tail}"))
}

fn starts_with_digit(s: &str) -> bool {
    s.bytes().next().is_some_and(|b| b.is_ascii_digit())
}

fn tile(title: &str) -> String {
    title
        .chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().collect())
        .unwrap_or_else(|| "?".into())
}

fn parse_id(id: &str) -> Result<RowId, ModelError> {
    hex_id::from_hex(id).ok_or(ModelError::NotFound)
}

/// The checked fields of an input, before they meet a record.
struct Checked {
    title: String,
    urls: Vec<LoginUrl>,
    username: String,
    password: Option<SecretValue>,
    notes: String,
    folder: Option<RowId>,
    totp: Option<Option<Totp>>,
}

// ---- The vault's logins -------------------------------------------------------

impl Vault {
    fn login_index(&self, id: &str) -> Result<usize, ModelError> {
        let id = parse_id(id)?;
        self.logins
            .iter()
            .position(|l| l.id == id)
            .ok_or(ModelError::NotFound)
    }

    fn login(&self, id: &str) -> Result<&LoginRec, ModelError> {
        Ok(&self.logins[self.login_index(id)?])
    }

    fn folder_by_name(&self, name: &str) -> Result<&FolderRec, ModelError> {
        self.folders
            .iter()
            .find(|f| f.name == name)
            .ok_or(ModelError::NotFound)
    }

    fn folder_name(&self, id: Option<RowId>) -> Option<String> {
        let id = id?;
        self.folders
            .iter()
            .find(|f| f.id == id)
            .map(|f| f.name.clone())
    }

    fn summary(&self, l: &LoginRec) -> LoginSummary {
        LoginSummary {
            id: hex_id::to_hex(&l.id),
            title: l.title.clone(),
            username: l.username.clone(),
            host: l.host(),
            tile: tile(&l.title),
            favorite: l.favorite,
            weak: l.weak(),
            folder: self.folder_name(l.folder),
        }
    }

    fn check(&self, i: LoginInput) -> Result<Checked, ModelError> {
        let mut urls = Vec::new();
        for u in i.urls {
            if u.url.trim().is_empty() {
                continue;
            }
            urls.push(LoginUrl {
                url: normalize_url(&u.url)?,
                rule: u.rule,
            });
        }
        if urls.len() > MAX_URLS {
            return Err(ModelError::TooManyUrls);
        }
        let mut title = i.title.trim().to_string();
        if title.is_empty()
            && let Some(u) = urls.first()
        {
            title = split_url(&u.url).map(|p| p.host).unwrap_or_default();
        }
        let n = title.chars().count();
        if n == 0 || n > MAX_TITLE || title.chars().any(char::is_control) {
            return Err(ModelError::BadTitle);
        }
        if i.username.chars().count() > MAX_USERNAME {
            return Err(ModelError::UsernameTooLong);
        }
        if i.notes.chars().count() > MAX_NOTES {
            return Err(ModelError::NotesTooLong);
        }
        let password = match i.password {
            Some(p) if !p.is_empty() => {
                check_value(&p)?;
                Some(SecretValue(p))
            }
            _ => None,
        };
        let folder = match i.folder.as_deref().map(str::trim) {
            Some(name) if !name.is_empty() => Some(self.folder_by_name(name)?.id),
            _ => None,
        };
        let totp = match i.totp {
            TotpChange::Keep => None,
            TotpChange::Remove => Some(None),
            TotpChange::Set(s) => Some(Some(Totp::parse(&s)?)),
        };
        Ok(Checked {
            title,
            urls,
            username: i.username.trim().to_string(),
            password,
            notes: i.notes,
            folder,
            totp,
        })
    }

    fn save_login(&mut self, rec: LoginRec) -> Result<(), ModelError> {
        self.write(&[put(rec.id, RecordRef::Login(&rec))?])?;
        match self.logins.iter_mut().find(|l| l.id == rec.id) {
            Some(l) => *l = rec,
            None => self.logins.push(rec),
        }
        Ok(())
    }

    /// Every login (no passwords): favourites first, then by title; with the sidebar's counts.
    pub fn logins_view(&self) -> LoginsView {
        let mut logins: Vec<LoginSummary> = self.logins.iter().map(|l| self.summary(l)).collect();
        logins.sort_by_cached_key(|l| (!l.favorite, l.title.to_lowercase(), l.id.clone()));
        let counts = LoginCounts {
            all: logins.len(),
            favorites: logins.iter().filter(|l| l.favorite).count(),
            weak: logins.iter().filter(|l| l.weak).count(),
        };
        let mut folders: Vec<FolderCount> = self
            .folders
            .iter()
            .map(|f| FolderCount {
                name: f.name.clone(),
                count: self
                    .logins
                    .iter()
                    .filter(|l| l.folder == Some(f.id))
                    .count(),
            })
            .collect();
        folders.sort_by_cached_key(|f| (f.name.to_lowercase(), f.name.clone()));
        LoginsView {
            logins,
            counts,
            folders,
        }
    }

    /// One login as the detail shows it; the code is the one at `now` (Unix seconds).
    pub fn login_detail(&self, id: &str, now: u64) -> Result<LoginDetail, ModelError> {
        let l = self.login(id)?;
        let last = l.passwords.len().saturating_sub(1);
        Ok(LoginDetail {
            summary: self.summary(l),
            urls: l.urls.clone(),
            has_password: l.current().is_some(),
            otp: l.totp.as_ref().map(|t| otp_view(t, now)),
            notes: l.notes.clone(),
            updated_at: l.updated_at.clone(),
            history: l
                .passwords
                .iter()
                .enumerate()
                .rev()
                .map(|(index, p)| PasswordVersion {
                    index,
                    at: p.at.clone(),
                    by: p.by,
                    current: index == last,
                })
                .collect(),
        })
    }

    /// The current password: for reveal and copy only.
    pub fn login_password(&self, id: &str) -> Result<Zeroizing<String>, ModelError> {
        let p = self.login(id)?.current().ok_or(ModelError::NotFound)?;
        Ok(Zeroizing::new(p.value.0.as_str().to_owned()))
    }

    pub fn login_username(&self, id: &str) -> Result<Zeroizing<String>, ModelError> {
        Ok(Zeroizing::new(self.login(id)?.username.clone()))
    }

    /// The one-time code at `now` (Unix seconds).
    pub fn login_otp(&self, id: &str, now: u64) -> Result<OtpView, ModelError> {
        let t = self.login(id)?.totp.as_ref().ok_or(ModelError::NotFound)?;
        Ok(otp_view(t, now))
    }

    /// The `index`th website, to open in the browser.
    pub fn login_url(&self, id: &str, index: usize) -> Result<String, ModelError> {
        self.login(id)?
            .urls
            .get(index)
            .map(|u| u.url.clone())
            .ok_or(ModelError::NotFound)
    }

    /// Returns the new login's id.
    pub fn create_login(
        &mut self,
        input: LoginInput,
        by: Actor,
        score: Scorer<'_>,
    ) -> Result<String, ModelError> {
        let c = self.check(input)?;
        let now = now_iso();
        let mut rec = LoginRec {
            id: crypto::random_id(),
            title: c.title,
            urls: c.urls,
            username: c.username,
            passwords: c
                .password
                .map(|value| PasswordRec {
                    value,
                    at: now.clone(),
                    by,
                })
                .into_iter()
                .collect(),
            score: 0,
            totp: c.totp.flatten(),
            notes: c.notes,
            folder: c.folder,
            favorite: false,
            created_at: now.clone(),
            updated_at: now,
        };
        rec.rescore(score);
        let id = hex_id::to_hex(&rec.id);
        self.save_login(rec)?;
        Ok(id)
    }

    /// Replaces the fields. A new password is appended; the old ones stay.
    pub fn update_login(
        &mut self,
        id: &str,
        input: LoginInput,
        by: Actor,
        score: Scorer<'_>,
    ) -> Result<(), ModelError> {
        let mut rec = self.login(id)?.clone();
        let c = self.check(input)?;
        let now = now_iso();
        rec.title = c.title;
        rec.urls = c.urls;
        rec.username = c.username;
        rec.notes = c.notes;
        rec.folder = c.folder;
        if let Some(t) = c.totp {
            rec.totp = t;
        }
        if let Some(value) = c.password
            && rec
                .current()
                .is_none_or(|p| p.value.0.as_str() != value.0.as_str())
        {
            rec.passwords.push(PasswordRec {
                value,
                at: now.clone(),
                by,
            });
        }
        rec.updated_at = now;
        rec.rescore(score);
        self.save_login(rec)
    }

    /// Bring back an old password by appending a copy. History is never rewritten.
    pub fn restore_login_password(
        &mut self,
        id: &str,
        index: usize,
        score: Scorer<'_>,
    ) -> Result<(), ModelError> {
        let mut rec = self.login(id)?.clone();
        let old = rec
            .passwords
            .get(index)
            .map(|p| p.value.clone())
            .ok_or(ModelError::NotFound)?;
        let now = now_iso();
        rec.passwords.push(PasswordRec {
            value: old,
            at: now.clone(),
            by: Actor::You,
        });
        rec.updated_at = now;
        rec.rescore(score);
        self.save_login(rec)
    }

    pub fn set_login_favorite(&mut self, id: &str, favorite: bool) -> Result<(), ModelError> {
        let mut rec = self.login(id)?.clone();
        rec.favorite = favorite;
        self.save_login(rec)
    }

    pub fn delete_login(&mut self, id: &str) -> Result<(), ModelError> {
        let i = self.login_index(id)?;
        let row = self.logins[i].id;
        self.write(&[Change::Delete { id: row }])?;
        self.logins.remove(i);
        Ok(())
    }

    pub fn login_search_index(&self) -> Vec<SearchLogin> {
        let mut out: Vec<SearchLogin> = self
            .logins
            .iter()
            .map(|l| SearchLogin {
                id: hex_id::to_hex(&l.id),
                title: l.title.clone(),
                host: l.host(),
                username: l.username.clone(),
            })
            .collect();
        out.sort_by_cached_key(|l| (l.title.to_lowercase(), l.id.clone()));
        out
    }

    // ---- Folders ----

    fn folder_taken(&self, name: &str, except: Option<RowId>) -> bool {
        let lower = name.to_lowercase();
        self.folders
            .iter()
            .any(|f| Some(f.id) != except && f.name.to_lowercase() == lower)
    }

    pub fn create_login_folder(&mut self, name: &str) -> Result<(), ModelError> {
        let name = project_name(name)?;
        if self.folder_taken(&name, None) {
            return Err(ModelError::NameTaken);
        }
        let rec = FolderRec {
            id: crypto::random_id(),
            name,
            created_at: now_iso(),
        };
        self.write(&[put(rec.id, RecordRef::LoginFolder(&rec))?])?;
        self.folders.push(rec);
        Ok(())
    }

    pub fn rename_login_folder(&mut self, name: &str, to: &str) -> Result<(), ModelError> {
        let to = project_name(to)?;
        let mut rec = self.folder_by_name(name)?.clone();
        if self.folder_taken(&to, Some(rec.id)) {
            return Err(ModelError::NameTaken);
        }
        rec.name = to;
        self.write(&[put(rec.id, RecordRef::LoginFolder(&rec))?])?;
        if let Some(f) = self.folders.iter_mut().find(|f| f.id == rec.id) {
            *f = rec;
        }
        Ok(())
    }

    /// Deletes the folder; its logins stay, in no folder.
    pub fn delete_login_folder(&mut self, name: &str) -> Result<(), ModelError> {
        let id = self.folder_by_name(name)?.id;
        let moved: Vec<LoginRec> = self
            .logins
            .iter()
            .filter(|l| l.folder == Some(id))
            .cloned()
            .map(|mut l| {
                l.folder = None;
                l
            })
            .collect();
        let mut changes = vec![Change::Delete { id }];
        for l in &moved {
            changes.push(put(l.id, RecordRef::Login(l))?);
        }
        self.write(&changes)?;
        self.folders.retain(|f| f.id != id);
        for l in moved {
            if let Some(slot) = self.logins.iter_mut().find(|x| x.id == l.id) {
                *slot = l;
            }
        }
        Ok(())
    }
}

fn otp_view(t: &Totp, now: u64) -> OtpView {
    OtpView {
        code: t.code_at(now),
        period: t.period(),
        seconds_left: t.seconds_left(now),
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize_url, tile};

    #[test]
    fn bare_host_with_port_is_a_host_not_a_scheme() {
        assert_eq!(
            normalize_url("localhost:3000").unwrap(),
            "https://localhost:3000"
        );
        assert!(normalize_url("mailto:me@example.com").is_err());
        assert!(normalize_url("javascript:alert(1)//x").is_err());
        assert!(normalize_url("javascript:/x").is_err());
    }

    #[test]
    fn a_colon_in_the_path_or_query_isnt_a_scheme() {
        for (raw, want) in [
            (
                "example.com/accounts:user",
                "https://example.com/accounts:user",
            ),
            (
                "https://example.com/accounts:user",
                "https://example.com/accounts:user",
            ),
            ("example.com/?next=a:b", "https://example.com/?next=a:b"),
        ] {
            assert_eq!(normalize_url(raw).unwrap(), want, "{raw}");
        }
    }

    #[test]
    fn tiles() {
        assert_eq!(tile("github"), "G");
        assert_eq!(tile("  ölberg"), "Ö");
        assert_eq!(tile("--"), "?");
    }
}
