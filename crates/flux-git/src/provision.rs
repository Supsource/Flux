//! Explicit creation and cloning. No cleanup of arbitrary destination trees.
use crate::{Cancel, Error, Repository, Result, cli::Git, discover, repository::owned};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::Mutex,
};
static WRITE: Mutex<()> = Mutex::new(());
#[derive(Clone, Copy, Default)]
pub enum License {
    #[default]
    None,
    Mit,
    Isc,
}
#[derive(Clone, Copy, Default)]
pub enum Ignore {
    #[default]
    None,
    Rust,
    Node,
    Python,
    Go,
    Java,
    General,
}
impl Ignore {
    fn text(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Rust => "/target/\n",
            Self::Node => "node_modules/\ndist/\n.env\n",
            Self::Python => "__pycache__/\n*.py[cod]\n.venv/\n",
            Self::Go => "*.test\n*.out\n/bin/\n",
            Self::Java => "*.class\n.gradle/\nbuild/\ntarget/\n",
            Self::General => ".DS_Store\nThumbs.db\n*.tmp\n",
        }
    }
}
#[derive(Default)]
pub struct Create {
    pub branch: String,
    pub readme: bool,
    pub ignore: Ignore,
    pub license: License,
    pub existing: bool,
    pub nested: bool,
}
pub struct CloneOptions {
    pub source: String,
    pub branch: String,
    pub shallow: bool,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Checking,
    Initializing,
    Cloning,
    Validating,
}
pub enum Operation {
    Create(Create),
    Clone(CloneOptions),
}
pub struct Request {
    pub parent: PathBuf,
    pub name: String,
    pub operation: Operation,
}

fn valid_branch(name: &str) -> Result<()> {
    if name.is_empty()
        || name == "HEAD"
        || name.starts_with('-')
        || name.chars().any(char::is_control)
        || gix::validate::reference::branch_name(format!("refs/heads/{name}").as_bytes().into())
            .is_err()
    {
        return Err(Error::Branch);
    }
    Ok(())
}
fn absent(p: &Path) -> Result<()> {
    match fs::symlink_metadata(p) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => Err(Error::Destination),
    }
}
impl Request {
    pub fn run(self, c: &Cancel, stage: impl FnMut(Stage)) -> Result<PathBuf> {
        self.run_with(c, None, stage)
    }
    pub fn run_with(
        self,
        c: &Cancel,
        credential: Option<crate::credential::Credential>,
        mut stage: impl FnMut(Stage),
    ) -> Result<PathBuf> {
        let _guard = WRITE.try_lock().map_err(|_| Error::Busy)?;
        stage(Stage::Checking);
        c.check()?;
        let name = &self.name;
        #[cfg(windows)]
        if matches!(
            name.split('.')
                .next()
                .unwrap_or_default()
                .trim_end()
                .to_ascii_uppercase()
                .as_str(),
            "CON"
                | "PRN"
                | "AUX"
                | "NUL"
                | "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        ) {
            return Err(Error::Destination);
        }

        if name.is_empty()
            || name.trim() != name
            || name.ends_with('.')
            || name.eq_ignore_ascii_case(".git")
            || name.contains(['/', '\\', ':', '*', '?', '"', '<', '>', '|'])
            || name.chars().any(char::is_control)
            || self.parent.as_os_str().is_empty()
        {
            return Err(Error::Destination);
        }
        let parent = self.parent.canonicalize()?;
        if !parent.is_dir()
            || parent
                .components()
                .any(|part| part.as_os_str().eq_ignore_ascii_case(".git"))
        {
            return Err(Error::Destination);
        }
        // Bare repositories and internal administrative trees are never destinations.
        match discover(&parent, c) {
            Err(Error::NotRepository) => (),
            Err(e) => return Err(e),
            Ok(root) => {
                let repo = Repository::open(&root, c)?;
                if repo.location().worktree.is_none()
                    || parent.starts_with(&repo.location().common_dir)
                    || parent.starts_with(&repo.location().git_dir)
                {
                    return Err(Error::Destination);
                }
                if !matches!(&self.operation, Operation::Create(o) if o.nested) {
                    return Err(Error::Nested);
                }
            }
        }
        let dst = parent.join(name);
        let existing = matches!(&self.operation,Operation::Create(o) if o.existing);
        if existing {
            if !fs::symlink_metadata(&dst)?.is_dir() {
                return Err(Error::Destination);
            }
            owned(&dst)?;
            absent(&dst.join(".git"))?;
            if dst.join("HEAD").try_exists()?
                && (dst.join("objects").try_exists()? || dst.join("commondir").try_exists()?)
            {
                return Err(Error::Destination);
            }
        } else {
            absent(&dst)?
        }
        match self.operation {
            Operation::Create(o) => {
                valid_branch(&o.branch)?;
                let license = match o.license {
                    License::None => String::new(),
                    License::Mit => include_str!("../../../LICENSE")
                        .replace("2026 Flux contributors", "[year] [copyright holder]"),
                    License::Isc => include_str!("isc.txt").to_owned(),
                };
                let files = [
                    (
                        "README.md",
                        if o.readme {
                            format!("# {name}\n")
                        } else {
                            String::new()
                        },
                    ),
                    (".gitignore", o.ignore.text().into()),
                    ("LICENSE", license),
                ];
                for (path, text) in &files {
                    if !text.is_empty() {
                        absent(&dst.join(path))?
                    }
                }
                stage(Stage::Initializing);
                c.check()?;
                if !existing {
                    fs::create_dir(&dst)?
                }
                gix::ThreadSafeRepository::init_opts(
                    &dst,
                    gix::create::Kind::WithWorktree,
                    Default::default(),
                    gix::open::Options::isolated()
                        .config_overrides([format!("init.defaultBranch={}", o.branch)]),
                )?;
                for (path, text) in files {
                    if !text.is_empty() {
                        fs::File::create_new(dst.join(path))?.write_all(text.as_bytes())?
                    }
                }
            }
            Operation::Clone(o) => {
                if !o.branch.is_empty() {
                    valid_branch(&o.branch)?
                }
                Git::discover()?.clone_into(&dst, o, credential, c, &mut stage)?;
            }
        }
        stage(Stage::Validating);
        let repo = Repository::open(&dst, c)?;
        if repo.location().root != dst.canonicalize()? {
            return Err(Error::Invalid);
        }
        Ok(repo.location().root.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn branch_and_template_validation() {
        for branch in [
            "",
            "HEAD",
            "-bad",
            "foo.lock",
            "bad ref",
            "a..b",
            "line\nbreak",
        ] {
            assert_eq!(valid_branch(branch), Err(Error::Branch))
        }
        valid_branch("feature/test").unwrap();
        for template in [
            Ignore::Rust,
            Ignore::Node,
            Ignore::Python,
            Ignore::Go,
            Ignore::Java,
            Ignore::General,
        ] {
            assert!(template.text().ends_with('\n'))
        }
    }
}
