use super::*;
use sha2::{Digest, Sha256};
use std::io::Read;
const LIMIT: usize = 32 * 1024 * 1024;
fn digest(data: &[u8]) -> String {
    {
        use std::fmt::Write;
        let mut hash = String::from("sha256:");
        for byte in Sha256::digest(data) {
            let _ = write!(hash, "{byte:02x}");
        }
        hash
    }
}
pub(crate) fn destination(raw: &str) -> Result<url::Url> {
    let url = url::Url::parse(raw).map_err(|_| Error::Transfer)?;
    let host = url.host_str().ok_or(Error::Transfer)?;
    let allowed = matches!(
        host,
        "release-assets.githubusercontent.com"
            | "objects.githubusercontent.com"
            | "pipelines.actions.githubusercontent.com"
            | "results-receiver.actions.githubusercontent.com"
    ) || host.ends_with(".blob.core.windows.net");
    if !allowed
        || url.scheme() != "https"
        || url.port().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || raw.contains(['@', '\\'])
        || raw.chars().any(char::is_control)
    {
        return Err(Error::Transfer);
    }
    Ok(url)
}
/// Render a bounded text snapshot. Escape sequences are never interpreted.
pub fn log_lines(raw: &[u8]) -> Result<Vec<String>> {
    if raw.len() > 4 * 1024 * 1024 || raw.contains(&0) || raw.starts_with(b"PK\x03\x04") {
        return Err(Error::Transfer);
    }
    let mut out = Vec::new();
    for line in String::from_utf8_lossy(raw).lines() {
        if out.len() == 50000 {
            out.push("… line limit reached".into());
            break;
        }
        let mut buf = String::new();
        let mut chars = line.chars().take(4096).peekable();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                match chars.next() {
                    Some('[') => {
                        chars.find(|c| ('@'..='~').contains(c));
                    }
                    Some(']') => {
                        while let Some(b) = chars.next() {
                            if b == '\x07' || b == '\x1b' && chars.next_if_eq(&'\\').is_some() {
                                break;
                            }
                        }
                    }
                    _ => (),
                }
            } else {
                buf.push(c)
            }
        }
        if line.chars().nth(4096).is_some() {
            buf.push_str(" … truncated")
        }
        out.push(clean(&buf, 4120))
    }
    Ok(out)
}
impl File {
    fn parse(v: &Value, repository: u64, parent: u64, artifact: bool) -> Result<Self> {
        if artifact && v["workflow_run"]["id"] != parent {
            return Err(Error::Mismatch);
        }
        Ok(Self {
            repository,
            parent,
            id: number(v, "id")?,
            artifact,
            name: text(v, "name")?.into(),
            size: v[if artifact { "size_in_bytes" } else { "size" }]
                .as_u64()
                .ok_or(Error::Response)?,
            digest: v["digest"].as_str().map(String::from),
        })
    }
}
impl Page {
    pub(super) fn file(&mut self, v: &Value, repo: u64, parent: u64, artifact: bool) -> Result<()> {
        let file = File::parse(v, repo, parent, artifact)?;
        let available = file.size <= LIMIT as u64
            && if artifact {
                v["expired"] == false
            } else {
                v["state"] == "uploaded"
            };
        let info = format!(
            "{} bytes   ·   {}   ·   {}",
            file.size,
            if available {
                "Choose folder…"
            } else {
                "Unavailable, expired or above 32 MiB"
            },
            if file.digest.is_some() {
                "Digest supplied"
            } else {
                "No digest"
            }
        );
        self.row(
            file.name.clone(),
            info,
            available.then_some(Choice::Download(file)),
        );
        Ok(())
    }
}
fn publish(
    folder: &Path,
    name: &str,
    data: &[u8],
    expected: Option<&str>,
    c: &Cancel,
) -> Result<()> {
    if expected.is_some_and(|s| s != digest(data))
        || !folder.is_absolute()
        || !folder.symlink_metadata().is_ok_and(|s| s.is_dir())
    {
        return Err(Error::Transfer);
    }
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(|_| Error::Transfer)?;
    file.write_all(data)
        .and_then(|_| file.as_file().sync_all())
        .map_err(|_| Error::Transfer)?;
    check(c)?;
    file.persist_noclobber(folder.join(name))
        .map_err(|_| Error::Transfer)?;
    Ok(())
}
impl Session<'_> {
    pub(super) fn bytes(&self, path: String, limit: usize) -> Result<Zeroizing<Vec<u8>>> {
        check(self.c)?;
        let data = self.service.http.send(Request::Download(
            self.token,
            format!("repos/{}/{path}", self.project.name),
            limit,
        ))?;
        check(self.c)?;
        Ok(data)
    }
    pub(super) fn download(&self, file: &File, dir: &Path) -> Result<Page> {
        let id = file.id;
        let path = if file.artifact {
            format!("actions/artifacts/{id}")
        } else {
            format!("releases/assets/{id}")
        };
        let v: Value = self.get(path.clone())?;
        if File::parse(&v, self.project.repository, file.parent, file.artifact)? != *file
            || file.size > LIMIT as u64
            || if file.artifact {
                v["expired"] != false
            } else {
                v["state"] != "uploaded"
            }
        {
            return Err(Error::Changed);
        }
        let bytes = self.bytes(
            if file.artifact {
                format!("{path}/zip")
            } else {
                path
            },
            LIMIT,
        )?;
        if bytes.len() as u64 != file.size {
            return Err(Error::Transfer);
        }
        let name = if file.artifact {
            format!("artifact-{id}.zip")
        } else {
            format!("asset-{id}.bin")
        };
        publish(dir, &name, &bytes, file.digest.as_deref(), self.c)?;
        Ok(Page::new(
            format!("Saved {name}"),
            if file.digest.is_some() {
                "SHA-256 verified"
            } else {
                "Size checked · no provider digest available"
            },
        ))
    }
    pub(super) fn upload(
        &self,
        id: u64,
        path: &Path,
        review: Option<(&String, &String, u64, &String)>,
    ) -> Result<Page> {
        let name = path
            .file_name()
            .and_then(|v| v.to_str())
            .filter(|v| {
                v.len() <= 120
                    && !v.starts_with('.')
                    && v.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
            })
            .ok_or(Error::Transfer)?;
        let meta = path.symlink_metadata().map_err(|_| Error::Transfer)?;
        if !path.is_absolute() || !meta.is_file() || meta.len() > LIMIT as u64 || meta.len() == 0 {
            return Err(Error::Transfer);
        }
        let mut data = Zeroizing::new(vec![]);
        std::fs::File::open(path)
            .map_err(|_| Error::Transfer)?
            .take((LIMIT + 1) as u64)
            .read_to_end(&mut data)
            .map_err(|_| Error::Transfer)?;
        if data.len() as u64 != meta.len() {
            return Err(Error::Changed);
        }
        let hash = digest(&data);
        let v = self.release(id)?;
        let revision = text(&v, "updated_at")?;
        if v["draft"] != true
            || v["immutable"] != false
            || rows(&v["assets"], 100)?
                .iter()
                .any(|a| label(a, "name").eq_ignore_ascii_case(name))
        {
            return Err(Error::Changed);
        }
        let size = meta.len();
        let Some((old, filename, bytes, expected)) = review else {
            let mut page = Page::new(
                "Upload to draft release",
                format!(
                    "Release #{id} · {}\n{name} · {size} bytes\n{hash}\nPublish these file contents to GitHub as a draft asset. Review for sensitive data first.",
                    text(&v, "tag_name")?
                ),
            );
            page.review(
                self.project,
                Mutation::Upload(
                    id,
                    revision.into(),
                    path.to_owned(),
                    name.into(),
                    size,
                    hash,
                ),
            );
            return Ok(page);
        };
        if old != revision || filename != name || bytes != size || expected != &hash {
            return Err(Error::Changed);
        }
        let key = json!({"kind":"asset","number":id});
        let fingerprint = serde_json::to_vec(&("asset", id, name)).map_err(metadata)?;
        let result = self.reserved("asset", &key, &fingerprint, || {
            check(self.c)?;
            let path = format!(
                "repos/{}/releases/{id}/assets?name={name}",
                self.project.name
            );
            decode(
                &self
                    .service
                    .http
                    .send(Request::Upload(self.token, path, &data))?,
            )
        })?;
        let asset = number(&result, "id").map_err(|_| Error::Pending)?;
        let seen = self.release(id).map_err(|_| Error::Pending)?;
        if !rows(&seen["assets"], 100)
            .map_err(|_| Error::Pending)?
            .iter()
            .any(|a| {
                a["id"] == asset
                    && a["name"] == name
                    && a["size"] == size
                    && a["state"] == "uploaded"
                    && a["digest"] == hash
            })
        {
            return Err(Error::Pending);
        }
        Ok(Page::new(
            "Upload verified",
            "GitHub reported the reviewed SHA-256 digest.",
        ))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn origins() {
        assert!(destination("https://release-assets.githubusercontent.com/a?sig=test").is_ok());
        for v in [
            "http://objects.githubusercontent.com/a",
            "https://objects.githubusercontent.com.example.org",
            "https://user@objects.githubusercontent.com",
            "https://localhost:8090/",
            "https://127.0.0.1",
            "https://objects.githubusercontent.com:8080",
        ] {
            assert!(destination(v).is_err())
        }
    }
    #[test]
    fn collision_and_corruption() {
        let tmp = tempfile::tempdir().unwrap();
        let c = Cancel::default();
        assert!(publish(tmp.path(), "x", b"hello", Some("wrong"), &c).is_err());
        publish(tmp.path(), "x", b"hello", Some(&digest(b"hello")), &c).unwrap();
        assert!(publish(tmp.path(), "x", b"edited", None, &c).is_err());
        assert_eq!(std::fs::read(tmp.path().join("x")).unwrap(), b"hello");
        c.cancel();
        assert!(publish(tmp.path(), "other", b"x", None, &c).is_err());
        assert_eq!(tmp.path().read_dir().unwrap().count(), 1)
    }
    #[test]
    fn log_bounds() {
        assert_eq!(
            log_lines(b"\x1b[31merror\x1b[0m\n\x1b]8;;url\x07text").unwrap(),
            ["error", "text"]
        );
        assert!(log_lines(b"PK\x03\x04").is_err());
        assert!(log_lines(&vec![b'x'; 4194305]).is_err());
        assert_eq!(log_lines(&vec![b'\n'; 60000]).unwrap().len(), 50001);
    }
}
