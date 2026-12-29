use super::*;
use std::{
    ffi::OsString,
    io::{Seek, SeekFrom},
    process::{Command, Stdio},
};
pub(super) struct Backend<'a> {
    pub loc: &'a Location,
    pub cancel: Cancel,
    isolated: bool,
    git: crate::cli::Git,
    dir: tempfile::TempDir,
    pub index: PathBuf,
}
impl<'a> Backend<'a> {
    pub fn new(s: &'a Snapshot, c: &Cancel) -> Result<Self> {
        Self::open(s, c, true)
    }
    pub(super) fn inspect(s: &'a Snapshot, c: &Cancel) -> Result<Self> {
        Self::open(s, c, false)
    }
    fn open(s: &'a Snapshot, c: &Cancel, copy: bool) -> Result<Self> {
        let loc = &*s.location;
        let git = crate::cli::Git::discover()?;
        let mut builder = tempfile::Builder::new();
        builder.prefix("flux-index-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let dir = builder.tempdir()?;
        let index = dir.path().join("index");
        if copy && s.index_stamp.is_some() {
            fs::write(&index, reviewed_index(s)?)?;
        }
        let b = Self {
            loc,
            cancel: c.clone(),
            isolated: false,
            git,
            dir,
            index,
        };
        if b.git.mutation_version(&loc.root, c)? < crate::cli::Version(2, 39, 0) {
            return Err(Failure::MissingGit);
        }
        Ok(b)
    }
    pub fn local_config(mut self) -> Self {
        self.isolated = true;
        self
    }
    pub fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(&self.git.executable);
        cmd.env_clear().current_dir(&self.loc.root);
        for k in [
            "HOME",
            "USERPROFILE",
            "XDG_CONFIG_HOME",
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
        ] {
            if let Some(v) = std::env::var_os(k) {
                cmd.env(k, v);
            }
        }
        if self.isolated {
            cmd.env("GIT_CONFIG_NOSYSTEM", "1").env(
                "GIT_CONFIG_GLOBAL",
                if cfg!(windows) { "NUL" } else { "/dev/null" },
            );
        }
        cmd.env("GIT_DIR", &self.loc.git_dir)
            .env("GIT_WORK_TREE", &self.loc.root)
            .env("GIT_INDEX_FILE", &self.index)
            .env("LC_ALL", "C")
            .env("GIT_NO_REPLACE_OBJECTS", "1")
            .env("GIT_NO_LAZY_FETCH", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("GIT_TERMINAL_PROMPT", "0")
            .args([
                "--no-pager",
                "--literal-pathspecs",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.splitIndex=false",
                "-c",
                "maintenance.auto=false",
                "-c",
                "gc.auto=0",
                "-c",
                "core.untrackedCache=false",
            ]);
        if args[0] != "config" {
            let mut hooks = OsString::from("core.hooksPath=");
            hooks.push(self.dir.path().join("disabled"));
            cmd.arg("-c").arg(hooks);
        }
        cmd.args(args).stdin(Stdio::null()).stderr(Stdio::null());
        cmd
    }
    pub fn run(&self, args: &[&str], input: &[u8]) -> Result<Vec<u8>> {
        let mut cmd = self.cmd(args);
        if !input.is_empty() {
            let mut f = tempfile::tempfile()?;
            f.write_all(input)?;
            f.seek(SeekFrom::Start(0))?;
            cmd.stdin(f);
        }
        let policy = match args[0] {
            "cat-file" | "write-tree" | "for-each-ref" => crate::process::Policy::Commit,
            _ => crate::process::Policy::Index,
        };
        Ok(crate::process::run(&mut cmd, policy, &self.cancel)?)
    }
    pub fn config(&self) -> Result<std::collections::HashMap<String, String>> {
        let out = self.run(&["config", "--includes", "--null", "--list"], &[])?;
        let mut cfg = std::collections::HashMap::new();
        for item in out.split(|b| *b == 0).filter(|b| !b.is_empty()) {
            let (key, v) = item.split_once_byte();
            cfg.insert(
                String::from_utf8_lossy(key).to_ascii_lowercase(),
                std::str::from_utf8(v)
                    .map_err(|_| Failure::Unsupported)?
                    .to_owned(),
            );
        }
        if [
            "extensions.partialclone",
            "extensions.refstorage",
            "core.sparsecheckout",
        ]
        .iter()
        .any(|key| cfg.contains_key(*key))
            || cfg.keys().any(|k| k.ends_with(".promisor"))
        {
            return Err(Failure::Unsupported);
        }
        Ok(cfg)
    }
    pub fn check_index_hooks(&self, cfg: &std::collections::HashMap<String, String>) -> Result<()> {
        if cfg.contains_key("core.hookspath")
            || cfg.keys().any(|key| key.starts_with("hook."))
            || self
                .loc
                .common_dir
                .join("hooks/post-index-change")
                .try_exists()?
        {
            return Err(Failure::Hooks);
        }
        Ok(())
    }
    pub fn attrs(&self, paths: &[PathBuf], partial: bool) -> Result<Vec<bool>> {
        let cfg = self.config()?;
        self.attributes(paths, partial, &cfg)
    }
    pub fn attributes(
        &self,
        paths: &[PathBuf],
        partial: bool,
        cfg: &std::collections::HashMap<String, String>,
    ) -> Result<Vec<bool>> {
        let autocrlf = cfg.get("core.autocrlf").is_some_and(|s| {
            !matches!(
                s.to_ascii_lowercase().as_str(),
                "false" | "no" | "off" | "0"
            )
        });
        let mut names = vec![];
        for p in paths {
            names.extend(raw(p)?);
            names.push(0)
        }
        let bytes = self.run(
            &[
                "check-attr",
                "--stdin",
                "-z",
                "filter",
                "working-tree-encoding",
                "ident",
                "text",
                "eol",
                "crlf",
            ],
            &names,
        )?;
        let mut fields = bytes.split(|b| *b == 0);
        let mut values = vec![];
        for path in paths {
            let name = raw(path)?;
            let mut normalize = false;
            let mut binary = false;
            for key in [
                "filter",
                "working-tree-encoding",
                "ident",
                "text",
                "eol",
                "crlf",
            ] {
                if fields.next() != Some(name.as_slice()) || fields.next() != Some(key.as_bytes()) {
                    return Err(Failure::Conversion);
                }
                let value = fields.next().ok_or(Failure::Conversion)?;
                match (key, value) {
                    ("text", b"unset") => binary = true,
                    ("text", b"set") | ("eol", b"lf" | b"crlf") => normalize = true,
                    (_, b"unspecified" | b"unset") => (),
                    _ => return Err(Failure::Conversion),
                }
            }
            // -text wins over eol. Explicit text rules override autocrlf guessing.
            normalize &= !binary;
            if (normalize && partial) || (!binary && !normalize && autocrlf) {
                return Err(Failure::Conversion);
            }
            values.push(normalize)
        }
        Ok(values)
    }
}
trait ConfigEntry {
    fn split_once_byte(&self) -> (&[u8], &[u8]);
}
impl ConfigEntry for [u8] {
    fn split_once_byte(&self) -> (&[u8], &[u8]) {
        match self.iter().position(|b| *b == 10) {
            Some(i) => (&self[..i], &self[i + 1..]),
            None => (self, b"true"),
        }
    }
}
pub(super) fn raw(path: &Path) -> Result<Vec<u8>> {
    crate::diff::endpoints::validate(path)?;
    Ok(gix::path::to_unix_separators_on_windows(
        gix::path::into_bstr(path).map_err(|_| Failure::Unsupported)?,
    )
    .to_vec())
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn opaque_path() {
        use std::os::unix::ffi::OsStrExt;
        let name = std::ffi::OsStr::from_bytes(b"file-\xff");
        assert_eq!(super::raw(name.as_ref()).unwrap(), name.as_bytes());
    }
}
