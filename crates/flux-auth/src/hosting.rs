//! GitHub.com repository identities. Never follow a provider-supplied URL.
use super::*;
#[derive(Deserialize, Default)]
pub struct Owner {
    pub id: u64,
    pub login: String,
    #[serde(rename = "type")]
    pub kind: String,
}
#[derive(Deserialize)]
pub struct Permissions {
    pub admin: bool,
    pub push: bool,
    pub pull: bool,
}
#[derive(Deserialize)]
pub struct Parent {
    pub id: u64,
    pub full_name: String,
}
#[derive(Deserialize, Default)]
pub struct Repo {
    pub allow_merge_commit: Option<bool>,
    pub id: u64,
    pub full_name: String,
    pub private: bool,
    pub owner: Owner,
    pub visibility: Option<String>,
    pub description: Option<String>,
    pub homepage: Option<String>,
    pub topics: Option<Vec<String>>,
    pub language: Option<String>,
    pub default_branch: Option<String>,
    pub updated_at: Option<String>,
    pub fork: bool,
    pub archived: bool,
    pub disabled: bool,
    pub permissions: Option<Permissions>,
    pub parent: Option<Parent>,
}
fn valid_name(name: &str) -> bool {
    github_path(&format!("https://github.com/{name}.git")).is_some()
}
pub fn remote_name(url: &str) -> Result<&str> {
    let name = [
        "https://github.com/",
        "git@github.com:",
        "ssh://git@github.com/",
    ]
    .into_iter()
    .find_map(|p| url.strip_prefix(p))
    .ok_or(Error::Destination)?;
    let name = name.strip_suffix(".git").unwrap_or(name);
    valid_name(name).then_some(name).ok_or(Error::Destination)
}
impl Repo {
    fn validate(&mut self) -> Result<()> {
        if self.id == 0
            || !valid(self.owner.id, &self.owner.login)
            || !valid_name(&self.full_name)
            || !self
                .full_name
                .split_once('/')
                .is_some_and(|(o, _)| o.eq_ignore_ascii_case(&self.owner.login))
            || self
                .parent
                .as_ref()
                .is_some_and(|p| p.id == 0 || p.id == self.id || !valid_name(&p.full_name))
        {
            return Err(Error::Response);
        }
        for s in [
            &mut self.description,
            &mut self.language,
            &mut self.default_branch,
            &mut self.updated_at,
        ]
        .into_iter()
        .flatten()
        {
            *s = s
                .chars()
                .filter(|c| {
                    !c.is_control() && !matches!(*c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
                })
                .take(256)
                .collect()
        }
        Ok(())
    }
    pub fn web(&self) -> String {
        format!("https://github.com/{}", self.full_name)
    }
    pub fn url(&self) -> String {
        format!("{}.git", self.web())
    }
    pub fn visibility(&self) -> &'static str {
        match self.visibility.as_deref() {
            Some("internal") => "Internal",
            _ if self.private => "Private",
            Some("public") | None => "Public",
            _ => "Unknown",
        }
    }
    pub fn access(&self) -> &'static str {
        match &self.permissions {
            Some(p) if p.admin => "Admin",
            Some(p) if p.push => "Write",
            Some(p) if p.pull => "Read",
            _ => "Unknown",
        }
    }
    pub fn matches(&self, q: &str) -> bool {
        q.split_whitespace().all(|word| match word {
            "org:" => self.owner.kind == "Organization",
            "fork:" => self.fork,
            "archived:" => self.archived,
            "private:" => self.private,
            "public:" => self.visibility() == "Public",
            _ => {
                if let Some(owner) = word.strip_prefix("owner:") {
                    self.owner.login.eq_ignore_ascii_case(owner)
                } else {
                    self.full_name.to_ascii_lowercase().contains(word)
                }
            }
        })
    }
}
pub fn page_data(raw: &[u8]) -> Result<Vec<Repo>> {
    if raw.len() > 1024 * 1024 {
        return Err(Error::Response);
    }
    let mut rows: Vec<Repo> = decode(raw)?;
    if rows.len() > 30 {
        return Err(Error::Response);
    }
    let mut ids = std::collections::HashSet::new();
    for row in &mut rows {
        row.validate()?;
        if !ids.insert(row.id) {
            return Err(Error::Response);
        }
    }
    Ok(rows)
}
impl Service {
    pub(super) fn lookup(&self, token: &str, name: &str, expected: Option<u64>) -> Result<Repo> {
        if !valid_name(name) {
            return Err(Error::Destination);
        }
        let mut repo: Repo = decode(&self.http.send(Request::Repository(token, name))?)?;
        repo.validate()?;
        if !repo.full_name.eq_ignore_ascii_case(name) || expected.is_some_and(|id| repo.id != id) {
            return Err(Error::Mismatch);
        }
        Ok(repo)
    }
    pub fn clone_credential(
        &self,
        id: u64,
        url: &str,
        expected: u64,
        c: &Cancel,
    ) -> Result<Credential> {
        let _guard = WRITER.try_lock().map_err(|_| Error::Busy)?;
        let mut a = load(&self.path)?;
        a.resolve(url, Some(id), None, None)?;
        let mut grant = self.verify(&mut a, Some(id), None, c)?;
        check(c)?;
        let repo = self.lookup(&grant.access_token, remote_name(url)?, Some(expected))?;
        if repo.disabled {
            return Err(Error::Denied);
        }
        check(c)?;
        Credential::github(url, Zeroizing::new(std::mem::take(&mut grant.access_token)))
            .map_err(|_| Error::Invalid)
    }
}
