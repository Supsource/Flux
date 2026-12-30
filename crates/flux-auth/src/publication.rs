//! Hosting only. Remote configuration and pushing remain separate Git reviews.
use super::*;
use sha2::{Digest, Sha256};
use std::sync::Arc;

#[derive(Clone)]
pub struct Publication {
    pub account: u64,
    pub owner: String,
    pub name: String,
    pub private: bool,
    pub source: Source,
}
#[derive(Clone)]
pub enum Source {
    Empty(Arc<flux_git::Snapshot>),
    Fork { full_name: String, id: u64 },
}
impl Publication {
    pub fn destination(&self) -> Result<String> {
        let name = &self.name;
        if !valid(self.account, &self.owner)
            || name.is_empty()
            || name.len() > 100
            || matches!(name.as_str(), "." | "..")
            || name.to_ascii_lowercase().ends_with(".git")
            || !name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        {
            return Err(Error::Name);
        }
        Ok(format!("{}/{}", self.owner, name))
    }
    fn confirm(&self, repo: &Repo) -> bool {
        repo.owner.id == self.account
            && repo.private == self.private
            && match &self.source {
                Source::Empty(_) => !repo.fork,
                Source::Fork { id, .. } => {
                    repo.fork && repo.parent.as_ref().is_some_and(|p| p.id == *id)
                }
            }
    }
}
impl Service {
    pub(super) fn publish(&self, p: &Publication, a: &mut Accounts, c: &Cancel) -> Result<Repo> {
        let dest = p.destination()?;
        let grant = self.verify(a, Some(p.account), None, c)?;
        if a.users[&p.account].login != p.owner {
            return Err(Error::Mismatch);
        }
        let token = &grant.access_token;
        let key = Sha256::digest(format!("{}/{}", p.account, p.name.to_ascii_lowercase()));
        let marker = self.path.with_extension(format!(
            "{}.submission",
            key.iter().map(|b| format!("{b:02x}")).collect::<String>()
        ));
        check(c)?;
        if marker.try_exists().map_err(metadata)? {
            // Never infer that a missing or inaccessible resource permits another POST.
            use std::io::Read;
            let mut record = String::new();
            std::fs::File::open(&marker)
                .and_then(|file| file.take(64).read_to_string(&mut record))
                .map_err(metadata)?;
            let id = record
                .strip_prefix("receipt-v1 ")
                .and_then(|v| v.parse::<u64>().ok())
                .filter(|v| *v != 0)
                .ok_or(Error::Submitted)?;
            return self.reconcile(p, token, &dest, id);
        }
        match &p.source {
            Source::Empty(snapshot) => {
                let current = flux_git::Repository::open(&snapshot.location.root, c)
                    .map_err(|_| Error::Destination)?
                    .snapshot(0, Default::default(), c)
                    .map_err(|_| Error::Destination)?;
                if current.location.git_dir != snapshot.location.git_dir
                    || current.metadata.head != snapshot.metadata.head
                    || !matches!(current.metadata.head, flux_git::Head::Attached(..))
                    || current.metadata.operation.is_some()
                {
                    return Err(Error::Destination);
                }
            }
            Source::Fork { full_name, id } => {
                let source = self.lookup(token, full_name, Some(*id))?;
                if p.private
                    || source.visibility() != "Public"
                    || source.private
                    || source.disabled
                    || source.owner.id == p.account
                    || !source.full_name.ends_with(&format!("/{}", p.name))
                {
                    return Err(Error::Denied);
                }
            }
        }
        check(c)?;
        let mut f = tempfile::NamedTempFile::new_in(self.path.parent().ok_or(Error::Metadata)?)
            .map_err(metadata)?;
        f.write_all(b"submitted-v1").map_err(metadata)?;
        f.as_file().sync_all().map_err(metadata)?;
        f.persist_noclobber(&marker).map_err(metadata)?;
        let reply = self.http.send(Request::Submit(token, p));
        let raw = match reply {
            Err(
                e @ (Error::Denied
                | Error::Rate
                | Error::Retry(_)
                | Error::Invalid
                | Error::Rejected),
            ) => {
                std::fs::remove_file(marker).map_err(metadata)?;
                return Err(e);
            }
            Err(_) => return Err(Error::Submitted),
            Ok(v) => v,
        };
        #[derive(Deserialize)]
        struct Receipt {
            id: u64,
            full_name: String,
        }
        let response: Receipt = decode(&raw).map_err(|_| Error::Submitted)?;
        if response.id == 0 || !response.full_name.eq_ignore_ascii_case(&dest) {
            return Err(Error::Submitted);
        }
        // Save the numeric receipt before polling. A later confirmation can only read.
        let mut receipt = tempfile::NamedTempFile::new_in(marker.parent().ok_or(Error::Submitted)?)
            .map_err(|_| Error::Submitted)?;
        write!(receipt, "receipt-v1 {}", response.id).map_err(|_| Error::Submitted)?;
        receipt.as_file().sync_all().map_err(|_| Error::Submitted)?;
        receipt.persist(marker).map_err(|_| Error::Submitted)?;
        check(c).map_err(|_| Error::Submitted)?;
        self.reconcile(p, token, &dest, response.id)
    }
    fn reconcile(&self, p: &Publication, token: &str, dest: &str, id: u64) -> Result<Repo> {
        let repo = self
            .lookup(token, dest, Some(id))
            .map_err(|_| Error::Submitted)?;
        if !p.confirm(&repo) {
            return Err(Error::Submitted);
        }
        Ok(repo)
    }
}
