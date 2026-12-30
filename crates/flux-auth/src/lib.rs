//! Synchronous, worker-only account operations. No implicit credential lookup.
mod api;
pub mod collaboration;
pub mod delivery;
pub mod pulls;
#[cfg(test)]
mod tests;
mod vault;
use api::{Http, Request};
use flux_git::{
    Cancel,
    credential::{Credential, github_path},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};
use vault::{Grant, Vault};
use zeroize::Zeroizing;

pub const VERIFY: &str = "https://github.com/login/device";
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Transfer,
    Graph,
    Changed,
    Pending,
    Name,
    Submitted,
    Rejected,
    Configuration,
    Missing,
    Locked,
    Storage,
    Metadata,
    Network,
    Timeout,
    Rate,
    Retry(u64),
    Invalid,
    Denied,
    Expired,
    Cancelled,
    Response,
    Mismatch,
    Destination,
    Busy,
}
impl Error {
    pub fn message(self) -> &'static str {
        match self {
            Self::Transfer => {
                "Transfer blocked. Check the destination, size, digest and file availability. Existing files are never replaced."
            }
            Self::Graph => {
                "GitHub returned incomplete discussion data. Check Discussions access and repository settings."
            }
            Self::Changed => "Revision or state changed. Refresh and review again.",
            Self::Pending => {
                "Submission recorded. Inspect GitHub before proceeding. Identical submissions are blocked."
            }
            Self::Name => {
                "Use 1–100 letters, numbers, dots, underscores or hyphens without a .git suffix."
            }
            Self::Submitted => {
                "Submission recorded. Inspect GitHub before continuing. Flux will not resubmit this name."
            }
            Self::Rejected => {
                "GitHub rejected this name or operation. Check the destination and permissions."
            }
            Self::Configuration => {
                "GitHub App unavailable. Configure FLUX_GITHUB_CLIENT_ID and enable device flow."
            }
            Self::Missing => "Account or credential missing. Connect again.",
            Self::Locked => "Unlock your credential store and allow Flux access.",
            Self::Storage => "Secure storage unavailable. Check keyring permissions and capacity.",
            Self::Metadata => {
                "Cannot read or save account details. Check profile data and permissions."
            }
            Self::Network => "GitHub unavailable. Check network and TLS settings.",
            Self::Timeout => "GitHub timed out. Retry when connected.",
            Self::Retry(_) | Self::Rate => {
                "GitHub rate limit reached. Wait at least a minute or until quota resets. No automatic retry."
            }
            Self::Invalid => "Invalid or revoked credential. Reconnect this account.",
            Self::Denied => {
                "Access denied. Check GitHub App installation and repository permissions."
            }
            Self::Expired => "Authorization expired. Start sign-in again.",
            Self::Cancelled => "Cancelled.",
            Self::Response => "Unexpected or oversized GitHub response. Retry later.",
            Self::Mismatch => {
                "GitHub identity changed. Verify the account and repository before continuing."
            }
            Self::Destination => "Unsupported destination. Choose a GitHub.com HTTPS repository.",
            Self::Busy => "Another account operation is running. Retry shortly.",
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Account {
    pub id: u64,
    pub login: String,
    pub name: Option<String>,
    pub connected: u64,
    pub verified: u64,
}
#[derive(Default, Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Accounts {
    pub users: BTreeMap<u64, Account>,
    pub primary: Option<u64>,
}
impl Accounts {
    pub fn resolve(
        &self,
        url: &str,
        operation: Option<u64>,
        remote: Option<u64>,
        repository: Option<u64>,
    ) -> Result<u64> {
        github_path(url).ok_or(Error::Destination)?;
        operation
            .or(remote)
            .or(repository)
            .or(self.primary)
            .filter(|id| self.users.contains_key(id))
            .ok_or(Error::Missing)
    }
}
#[derive(Deserialize)]
struct User {
    id: u64,
    login: String,
    name: Option<String>,
}
mod hosting;
mod publication;
pub use hosting::*;
pub use publication::*;
pub enum Action {
    Publish(Publication),
    Load,
    Connect(Option<u64>),
    Validate(u64),
    Default(u64),
    Remove(u64),
    Browse(u64, u16),
    Inspect(u64, String, Option<u64>),
    Remote(u64, std::sync::Arc<flux_git::Snapshot>, String, Option<u64>),
}
#[derive(Default)]
pub struct PageInfo {
    pub next: bool,
    pub remaining: Option<u64>,
    pub reset: Option<u64>,
}
pub struct Reply {
    pub page: PageInfo,
    pub accounts: Accounts,
    pub repos: Vec<Repo>,
}
fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|v| v.as_secs())
        .map_err(|_| Error::Metadata)
}
fn check(c: &Cancel) -> Result<()> {
    c.check().map_err(|_| Error::Cancelled)
}
fn decode<T: serde::de::DeserializeOwned>(raw: &[u8]) -> Result<T> {
    serde_json::from_slice(raw).map_err(|_| Error::Response)
}
fn valid(id: u64, login: &str) -> bool {
    id != 0
        && !login.is_empty()
        && login.len() <= 100
        && login
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_".contains(&b))
}
fn metadata<T>(_: T) -> Error {
    Error::Metadata
}

pub fn load(path: &Path) -> Result<Accounts> {
    let bytes = match std::fs::File::open(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Accounts::default()),
        f => {
            use std::io::Read;
            let mut data = Vec::new();
            f.map_err(metadata)?
                .take(1024 * 1024 + 1)
                .read_to_end(&mut data)
                .map_err(metadata)?;
            data
        }
    };
    let a: Accounts = serde_json::from_slice(&bytes).map_err(metadata)?;
    if bytes.len() > 1024 * 1024
        || a.primary.is_some_and(|id| !a.users.contains_key(&id))
        || a.users
            .iter()
            .any(|(&id, u)| id != u.id || !valid(id, &u.login))
    {
        return Err(Error::Metadata);
    }
    Ok(a)
}
fn save(path: &Path, a: &Accounts) -> Result<()> {
    let dir = path.parent().ok_or(Error::Metadata)?;
    std::fs::create_dir_all(dir).map_err(metadata)?;
    let mut file = tempfile::NamedTempFile::new_in(dir).map_err(metadata)?;
    let data = serde_json::to_vec(a).map_err(metadata)?;
    if data.len() > 1024 * 1024 {
        return Err(Error::Metadata);
    }
    file.write_all(&data).map_err(metadata)?;
    file.as_file().sync_all().map_err(metadata)?;
    file.persist(path).map_err(metadata)?;
    Ok(())
}

static WRITER: Mutex<()> = Mutex::new(());
pub struct Service {
    path: PathBuf,
    client: String,
    vault: Box<dyn Vault + Send>,
    http: Box<dyn Http + Send>,
}
impl Service {
    pub fn new(path: PathBuf) -> Self {
        use sha2::{Digest, Sha256};
        let client = if cfg!(debug_assertions) {
            std::env::var("FLUX_GITHUB_CLIENT_ID").ok()
        } else {
            option_env!("FLUX_GITHUB_CLIENT_ID").map(str::to_owned)
        }
        .unwrap_or_default();
        let mut hash = Sha256::new();
        hash.update(path.as_os_str().as_encoded_bytes());
        hash.update([0, u8::from(cfg!(debug_assertions))]);
        hash.update(client.as_bytes());
        let ns = format!(
            "org.fluxdesktop.github.{}",
            hash.finalize()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect::<String>()
        );
        // Never operate on metadata belonging to another build or registration.
        let path = path.with_extension(format!("{ns}.json"));
        Self {
            path,
            client,
            vault: Box::new(vault::Native(ns)),
            http: Box::new(api::Github),
        }
    }
    pub fn metadata_path(&self) -> &Path {
        &self.path
    }
    fn configured(&self) -> Result<()> {
        if self.client.starts_with("Iv")
            && (10..=64).contains(&self.client.len())
            && self.client.bytes().all(|b| b.is_ascii_alphanumeric())
        {
            Ok(())
        } else {
            Err(Error::Configuration)
        }
    }
    fn verify(
        &self,
        a: &mut Accounts,
        expected: Option<u64>,
        new: Option<Grant>,
        c: &Cancel,
    ) -> Result<Grant> {
        self.configured()?;
        check(c)?;
        let mut replace = new.is_some();
        let mut rotated = false;
        let mut grant = match new {
            Some(g) => g,
            None => {
                let id = expected.ok_or(Error::Missing)?;
                if !a.users.contains_key(&id) {
                    return Err(Error::Missing);
                }
                self.vault.get(id)?
            }
        };
        let age = now()?.saturating_sub(grant.issued);
        if grant
            .expires_in
            .is_some_and(|ttl| age.saturating_add(60) >= ttl)
        {
            if grant.refresh_token.is_empty()
                || grant.refresh_token_expires_in.is_some_and(|ttl| age >= ttl)
            {
                return Err(Error::Expired);
            }
            check(c)?;
            grant = api::refresh(&*self.http, &self.client, &grant.refresh_token)?;
            replace = true;
            rotated = true;
        }
        if !rotated {
            check(c)?;
        }
        let user: User = decode(&self.http.send(Request::User(&grant.access_token))?)?;
        if !rotated {
            check(c)?;
        }
        let id = user.id;
        if !valid(id, &user.login) {
            return Err(Error::Response);
        }
        if expected.is_some_and(|e| e != id) {
            return Err(Error::Mismatch);
        }
        let verified = now()?;
        let old = a.users.get(&id);
        let connected = old.map_or(verified, |u| u.connected);
        let fresh = old.is_none();
        if replace {
            self.vault.put(id, &grant)?
        }
        if a.users.is_empty() {
            a.primary = Some(id)
        }
        a.users.insert(
            id,
            Account {
                id,
                login: user.login,
                name: user.name.map(|s| {
                    s.chars()
                        .filter(|c| {
                            !c.is_control()
                                && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                        })
                        .take(64)
                        .collect()
                }),
                connected,
                verified,
            },
        );
        if let Err(e) = save(&self.path, a) {
            if fresh && replace {
                self.vault.delete(id)?
            }
            return Err(e);
        }
        Ok(grant)
    }

    pub fn execute(
        &self,
        action: Action,
        c: &Cancel,
        display: impl FnOnce(String),
    ) -> Result<Reply> {
        let _guard = WRITER.try_lock().map_err(|_| Error::Busy)?;
        check(c)?;
        let mut a = load(&self.path)?;
        let mut repos = Vec::new();
        let mut info = PageInfo::default();
        match action {
            Action::Load => {}
            Action::Publish(p) => repos.push(self.publish(&p, &mut a, c)?),
            Action::Default(id) => {
                if !a.users.contains_key(&id) {
                    return Err(Error::Missing);
                }
                a.primary = Some(id);
                save(&self.path, &a)?;
            }
            Action::Remove(id) => {
                if a.users.remove(&id).is_none() {
                    return Err(Error::Missing);
                }
                self.configured()?;
                self.vault.delete(id)?;
                if a.primary == Some(id) {
                    a.primary = None
                }
                save(&self.path, &a)?;
            }
            Action::Connect(expected) => {
                self.configured()?;
                let grant = api::authorize(&*self.http, &self.client, c, display)?;
                self.verify(&mut a, expected, Some(grant), c)?;
            }
            Action::Validate(id) => {
                self.verify(&mut a, Some(id), None, c)?;
            }
            Action::Remote(id, snap, remote, expected) => {
                let state =
                    flux_git::remote::State::inspect(snap, c).map_err(|_| Error::Destination)?;
                let url = state
                    .remote(&remote)
                    .and_then(|r| r.destination(false))
                    .map_err(|_| Error::Destination)?;
                let name = remote_name(url)?;
                let grant = self.verify(&mut a, Some(id), None, c)?;
                check(c)?;
                repos.push(self.lookup(&grant.access_token, name, expected)?);
            }
            Action::Inspect(id, name, expected) => {
                let grant = self.verify(&mut a, Some(id), None, c)?;
                check(c)?;
                repos.push(self.lookup(&grant.access_token, &name, expected)?);
            }
            Action::Browse(id, page) => {
                if page == 0 {
                    return Err(Error::Response);
                }
                let grant = self.verify(&mut a, Some(id), None, c)?;
                check(c)?;
                repos = page_data(&self.http.send(Request::Repos(
                    &grant.access_token,
                    page,
                    &mut info,
                ))?)?;
            }
        }
        check(c)?;
        Ok(Reply {
            accounts: a,
            repos,
            page: info,
        })
    }
    pub fn credential(&self, id: u64, url: &str, c: &Cancel) -> Result<Credential> {
        let _guard = WRITER.try_lock().map_err(|_| Error::Busy)?;
        let mut a = load(&self.path)?;
        a.resolve(url, Some(id), None, None)?;
        let mut grant = self.verify(&mut a, Some(id), None, c)?;
        check(c)?;
        Credential::github(url, Zeroizing::new(std::mem::take(&mut grant.access_token)))
            .map_err(|_| Error::Invalid)
    }
}
