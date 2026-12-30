use super::*;
use std::io::Read;
#[derive(Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub prerelease: bool,
    id: Option<u64>,
    updated: String,
    sha: String,
    assets: Vec<(u64, String, u64)>,
    account: u64,
    repository: u64,
}
impl Draft {
    fn from(v: &Value, p: &Project) -> Result<Self> {
        let assets = rows(&v["assets"], 100)?
            .iter()
            .map(|a| {
                Ok((
                    number(a, "id")?,
                    text(a, "name")?.to_owned(),
                    number(a, "size")?,
                ))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            account: p.account,
            repository: p.repository,
            id: Some(number(v, "id")?),
            updated: text(v, "updated_at")?.into(),
            tag: text(v, "tag_name")?.into(),
            title: v["name"].as_str().unwrap_or_default().into(),
            notes: v["body"].as_str().unwrap_or_default().into(),
            prerelease: v["prerelease"].as_bool().ok_or(Error::Response)?,
            assets,
            ..Default::default()
        })
    }
    fn validate(&self, p: &Project) -> Result<()> {
        if (self.account != 0 || self.repository != 0)
            && (self.account != p.account || self.repository != p.repository)
        {
            return Err(Error::Mismatch);
        }
        if self.title.len() > 256
            || self.notes.len() > 32000
            || self.tag.len() > 128
            || self.title.chars().any(char::is_control)
            || self.notes.contains('\0')
            || self.tag.chars().any(char::is_control)
        {
            return Err(Error::Response);
        }
        Ok(())
    }
    pub fn editing(&self) -> bool {
        self.id.is_some()
    }
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    account: u64,
    repository: u64,
    revision: u64,
    updated: u64,
    draft: Option<Draft>,
}
pub(super) fn local(
    path: &Path,
    p: &Project,
    change: Option<(u64, Option<Draft>)>,
) -> Result<Page> {
    let mut state = if path.try_exists().map_err(metadata)? {
        if !path.symlink_metadata().map_err(metadata)?.is_file() {
            return Err(Error::Metadata);
        }
        let mut bytes = vec![];
        std::fs::File::open(path)
            .map_err(metadata)?
            .take(262145)
            .read_to_end(&mut bytes)
            .map_err(metadata)?;
        if bytes.len() > 262144 {
            return Err(Error::Metadata);
        }
        let s: Stored = decode(&bytes).map_err(metadata)?;
        if s.account != p.account || s.repository != p.repository {
            return Err(Error::Mismatch);
        }
        if let Some(d) = &s.draft {
            d.validate(p)?
        }
        s
    } else {
        Stored {
            account: p.account,
            repository: p.repository,
            revision: 0,
            updated: 0,
            draft: None,
        }
    };
    if let Some((revision, draft)) = change {
        if revision != state.revision
            || matches!((&draft,&state.draft),(Some(new),Some(old)) if old.id!=new.id||old.updated!=new.updated||old.tag!=new.tag)
        {
            return Err(Error::Changed);
        }
        if let Some(d) = &draft {
            d.validate(p)?
        }
        state.revision = revision.checked_add(1).ok_or(Error::Metadata)?;
        state.updated = now()?;
        state.draft = draft;
        let data = serde_json::to_vec(&state).map_err(metadata)?;
        if data.len() > 262144 {
            return Err(Error::Metadata);
        }
        let mut tmp = tempfile::NamedTempFile::new_in(path.parent().ok_or(Error::Metadata)?)
            .map_err(metadata)?;
        tmp.write_all(&data)
            .and_then(|_| tmp.as_file().sync_all())
            .map_err(metadata)?;
        tmp.persist(path).map_err(metadata)?;
    }
    let mut page = Page::new(
        "Local release draft",
        "One plaintext draft on this device. Save explicitly before leaving. Sending does not delete it.",
    );
    page.revision = state.revision;
    if let Some(d) = state.draft {
        page.row(
            format!("Restore · {}", d.tag),
            &d.title,
            Some(Choice::Edit(d.clone())),
        );
        page.draft = Some(d)
    } else {
        page.row(
            "Compose release",
            "Start locally with an existing hosted tag",
            Some(Choice::Edit(Draft::default())),
        )
    }
    Ok(page)
}
impl Session<'_> {
    pub(super) fn release(&self, id: u64) -> Result<Value> {
        let v: Value = self.get(format!("releases/{id}"))?;
        if number(&v, "id")? != id {
            return Err(Error::Mismatch);
        }
        Ok(v)
    }
    pub(super) fn releases(&self, route: Route, n: u16, writer: bool) -> Result<Page> {
        let p = self.project;
        match route {
            Route::Releases => {
                let mut page = Page::new(
                    "Releases",
                    "GitHub releases · hosted tags and local tags are separate.",
                );
                let v = self.batch("releases", n, &mut page)?;
                for item in rows(&v, 20)? {
                    let state = if item["draft"] == true {
                        "Draft"
                    } else if item["prerelease"] == true {
                        "Prerelease"
                    } else {
                        "Published"
                    };
                    page.visit(
                        format!("{}   ·   {}", text(item, "tag_name")?, state),
                        format!(
                            "{}   ·   {}",
                            label(item, "name"),
                            label(item, "created_at")
                        ),
                        Route::Release(number(item, "id")?),
                    )
                }
                page.web(p, "releases");
                Ok(page)
            }
            Route::Release(id) => {
                let v = self.release(id)?;
                let mut page = Page::new(
                    format!("{}   ·   {}", text(&v, "tag_name")?, label(&v, "name")),
                    format!(
                        "{}   ·   {}   ·   @{}\n\n{}",
                        if v["draft"] == true {
                            "Draft"
                        } else {
                            "Published"
                        },
                        if v["prerelease"] == true {
                            "Prerelease"
                        } else {
                            "Standard"
                        },
                        label(&v["author"], "login"),
                        clean(v["body"].as_str().unwrap_or_default(), 32000)
                    ),
                );
                page.visit("Release assets", "Inspect and download", Route::Assets(id));
                if writer && v["draft"] == false {
                    page.row("Published release", "Edit on GitHub", None)
                }
                if writer && v["draft"] == true && v["immutable"] == false {
                    let d = Draft::from(&v, p)?;
                    page.row(
                        "Edit hosted draft",
                        "Only title, notes and prerelease state",
                        Some(Choice::Edit(d.clone())),
                    );
                    page.row(
                        "Upload asset…",
                        "One file · 32 MiB maximum",
                        Some(Choice::Upload(id)),
                    );
                    page.row(
                        "Publish release…",
                        "Review the hosted draft and all its assets",
                        Some(Choice::Publish(d)),
                    )
                }
                page.web(p, "releases");
                Ok(page)
            }
            Route::Assets(id) => {
                self.release(id)?;
                let mut page = Page::new(
                    "Release assets",
                    "Choose a folder to save an inert .bin file. Existing files are preserved.",
                );
                let v = self.batch(&format!("releases/{id}/assets"), n, &mut page)?;
                for a in rows(&v, 20)? {
                    page.file(a, p.repository, id, false)?
                }
                Ok(page)
            }
            _ => Err(Error::Response),
        }
    }
    fn hosted_tag(&self, tag: &str) -> Result<String> {
        if tag.len() > 128
            || tag.is_empty()
            || tag.starts_with('.')
            || tag.ends_with('.')
            || tag.contains("..")
            || !tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(Error::Name);
        }
        let v: Value = self.get(format!("git/ref/tags/{tag}"))?;
        let sha = text(&v["object"], "sha")?;
        if v["ref"] != format!("refs/tags/{tag}") || v["object"]["type"] != "commit" || !oid(sha) {
            return Err(Error::Changed);
        }
        Ok(sha.into())
    }
    pub(super) fn generate_notes(&self, tag: &str) -> Result<Page> {
        let sha = self.hosted_tag(tag)?;
        let v: Value = self.call(
            "releases/generate-notes".into(),
            Some((
                Verb::GenerateNotes,
                json!({"tag_name":tag,"target_commitish":sha}),
            )),
            &mut PageInfo::default(),
        )?;
        let notes = text(&v, "body")?;
        if notes.len() > 32000 || notes.contains('\0') {
            return Err(Error::Response);
        }
        Ok(Page::new("GitHub-generated notes", notes))
    }
    pub(super) fn release_change(&self, draft: &Draft, publish: bool, send: bool) -> Result<Page> {
        let p = self.project;
        draft.validate(p)?;
        let tag = &draft.tag;
        if draft.title.trim().is_empty() {
            return Err(Error::Name);
        }
        let mut d = draft.clone();
        if let Some(id) = d.id {
            let current = self.release(id)?;
            let before = Draft::from(&current, p)?;
            if current["draft"] != true
                || current["immutable"] != false
                || before.tag != d.tag
                || before.updated != d.updated
                || before.assets != d.assets
                || publish
                    && (before.title != d.title
                        || before.notes != d.notes
                        || before.prerelease != d.prerelease)
            {
                return Err(Error::Changed);
            }
        } else if publish {
            return Err(Error::Changed);
        }
        let sha = self.hosted_tag(tag)?;
        if send && sha != d.sha {
            return Err(Error::Changed);
        }
        d.sha = sha.clone();
        let action = if publish {
            "Publish release"
        } else if d.id.is_some() {
            "Update hosted draft"
        } else {
            "Create hosted draft"
        };
        if !send {
            let mut page = Page::new(
                action,
                format!(
                    "Hosted tag {tag}   ·   {}\n{sha}\n{}\n{}\n\n{}",
                    if d.prerelease {
                        "Prerelease"
                    } else {
                        "Standard"
                    },
                    if publish {
                        "Publication exposes notes and assets to repository readers, including everyone for public repositories."
                    } else {
                        "This changes a draft on GitHub. Publication is separate."
                    },
                    d.title,
                    d.notes
                ),
            );
            for (_, name, size) in &d.assets {
                page.row(name, format!("{size} bytes"), None)
            }
            page.review(p, Mutation::Release(d, publish));
            return Ok(page);
        }
        let mut body =
            json!({"name":d.title,"body":d.notes,"draft":!publish,"prerelease":d.prerelease});
        let (path, verb) = if let Some(id) = d.id {
            (format!("releases/{id}"), Verb::Patch)
        } else {
            body["tag_name"] = json!(tag);
            body["target_commitish"] = json!(sha);
            ("releases".into(), Verb::Post)
        };
        let key = json!({"kind":"release","number":d.id,"head":sha});
        let fingerprint = serde_json::to_vec(&(action, tag, d.id, &d.updated)).map_err(metadata)?;
        let result = self.reserved(action, &key, &fingerprint, || {
            self.call(path, Some((verb, body)), &mut PageInfo::default())
        })?;
        let id = number(&result, "id").map_err(|_| Error::Pending)?;
        let after = self.release(id).map_err(|_| Error::Pending)?;
        let observed = Draft::from(&after, p).map_err(|_| Error::Pending)?;
        let seen: Value = self
            .get(format!("git/ref/tags/{tag}"))
            .map_err(|_| Error::Pending)?;
        if seen["object"]["sha"] != sha
            || d.id.is_some_and(|old| old != id)
            || observed.title != d.title
            || observed.notes != d.notes
            || observed.tag != *tag
            || observed.prerelease != d.prerelease
            || observed.assets != d.assets
            || after["draft"] != !publish
        {
            return Err(Error::Pending);
        }
        let mut page = Page::new("Release verified", action);
        page.visit("Inspect release", tag, Route::Release(id));
        Ok(page)
    }
}
