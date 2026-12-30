use super::*;
use std::collections::{HashMap, HashSet};

pub(super) fn inspect(m: &Member, common: &Path, c: &Cancel) -> Result<Inspection> {
    inspect_at(m, common, &m.root, c)
}
fn inspect_at(m: &Member, common: &Path, back: &Path, c: &Cancel) -> Result<Inspection> {
    if m.prunable.is_some() || fs::canonicalize(&m.root)? != m.root {
        return Err(Issue::Invalid);
    }
    let r = Repository::open(&m.root, c)?;
    let loc = r.location().clone();
    if loc.root != m.root || loc.common_dir != common || m.main == (loc.kind == Kind::Linked) {
        return Err(Issue::Invalid);
    }
    if !m.main {
        let backlink = loc.git_dir.join("gitdir");
        let meta = fs::symlink_metadata(&backlink)?;
        if loc.git_dir.parent() != Some(common.join("worktrees").as_path())
            || !meta.is_file()
            || meta.len() > 32768
            || !fs::symlink_metadata(m.root.join(".git"))?.is_file()
        {
            return Err(Issue::Invalid);
        }
        let raw = fs::read(backlink)?;
        if native(raw.strip_suffix(b"\n").unwrap_or(&raw))? != back.join(".git") {
            return Err(Issue::Invalid);
        }
    }
    let s = r.snapshot(
        0,
        Options {
            ignored: true,
            summary_only: true,
            ..Default::default()
        },
        c,
    )?;
    let h = &s.metadata.head;
    if !m.bare
        && (h.commit().map(|v| &v.id.0)
            != m.head.as_ref().filter(|s| !s.bytes().all(|b| b == b'0'))
            || h.branch().map(|v| v.0.as_slice())
                != m.branch
                    .as_deref()
                    .and_then(|s| s.strip_prefix("refs/heads/"))
                    .map(str::as_bytes))
    {
        return Err(Issue::Invalid);
    }
    Ok(Inspection {
        location: loc,
        summary: s.status.as_ref().map(|v| v.summary).unwrap_or_default(),
        operation: s.metadata.operation,
        index: s.index_stamp,
    })
}
fn present(p: &Path) -> Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_symlink() => Err(Issue::Unsafe),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
pub(super) fn policy(b: &Backend) -> Result<()> {
    let common = &b.loc.common_dir;
    if !matches!(b.loc.kind, Kind::Linked | Kind::WorkingTree) || !present(&common.join("config"))?
    {
        return Err(Issue::Unsafe);
    }
    let cfg = b.config()?;
    b.check_index_hooks(&cfg)?;
    if cfg.keys().any(|k| {
        k.starts_with("include")
            || k.starts_with("filter.")
            || matches!(
                k.as_str(),
                "core.worktree"
                    | "core.alternaterefscommand"
                    | "extensions.worktreeconfig"
                    | "submodule.recurse"
                    | "extensions.objectformat"
            )
    }) {
        return Err(Issue::Unsafe);
    }
    for name in [
        "hooks/post-checkout",
        "hooks/reference-transaction",
        "config.lock",
        "packed-refs.lock",
    ] {
        if present(&common.join(name))? {
            return Err(Issue::Unsafe);
        }
    }
    let mut dirs = vec![common.clone()];
    if present(&common.join("worktrees"))? {
        for d in fs::read_dir(common.join("worktrees"))? {
            let d = d?;
            if !d.file_type()?.is_dir() || dirs.len() > 4096 {
                return Err(Issue::Unsafe);
            }
            dirs.push(d.path())
        }
    }
    for dir in dirs {
        b.cancel.check()?;
        for n in ["HEAD", "index", "gitdir", "commondir", "locked"] {
            present(&dir.join(n))?;
        }
        for n in [
            "index.lock",
            "HEAD.lock",
            "rebase-merge",
            "rebase-apply",
            "sequencer",
            "BISECT_START",
            "MERGE_HEAD",
            "CHERRY_PICK_HEAD",
            "REVERT_HEAD",
        ] {
            if present(&dir.join(n))? {
                return Err(Issue::Unsafe);
            }
        }
    }
    Ok(())
}
pub(super) fn destination_ok(dest: &Path, f: &Family) -> Result<()> {
    let parent = dest.parent().ok_or(Issue::Destination)?;
    if dest.file_name().is_none_or(|name| {
        parent.join(name).as_os_str() != dest.as_os_str() || name.eq_ignore_ascii_case(".git")
    }) || !dest.is_absolute()
        || dest.to_string_lossy().chars().any(char::is_control)
        || parent.canonicalize().ok().as_deref() != Some(parent)
        || present(dest)?
        || f.entries
            .iter()
            .any(|m| dest.starts_with(&m.root) || m.root.starts_with(dest))
        || dest.starts_with(&f.snap.location.common_dir)
        || !matches!(
            crate::discover(parent, &Cancel::default()),
            Err(crate::Error::NotRepository)
        )
    {
        return Err(Issue::Destination);
    }
    crate::repository::owned(parent)?;
    Ok(())
}
pub(super) fn validate_source(
    f: &Family,
    b: &Backend,
    source: &Source,
    id: &str,
    c: &Cancel,
) -> Result<()> {
    if id.len() != 40
        || !id.bytes().all(|v| v.is_ascii_hexdigit())
        || b.run(&["cat-file", "-t", id], &[])? != b"commit\n"
    {
        return Err(Issue::Invalid);
    }
    match source {
        Source::New(n) => crate::branches::Catalog::inspect(f.snap.clone(), c)
            .and_then(|cat| cat.valid_name(n))
            .map_err(|_| Issue::Occupied)?,
        Source::Existing(n) => {
            let name = format!("refs/heads/{n}");
            if n.starts_with('-')
                || n == "HEAD"
                || n.len() == 40
                || f.entries.iter().any(|m| m.branch.as_ref() == Some(&name))
                || !f
                    .snap
                    .metadata
                    .references
                    .iter()
                    .any(|r| r.name == name.as_bytes() && r.target.0 == id)
                || b.run(&["rev-parse", "--verify", &name], &[])? != format!("{id}\n").as_bytes()
                || b.run(&["rev-parse", "--symbolic-full-name", n], &[])?
                    != format!("{name}\n").as_bytes()
            {
                return Err(Issue::Occupied);
            }
        }
        Source::Detached => (),
    }
    tree(b, id)?;
    Ok(())
}
fn tree(b: &Backend, id: &str) -> Result<HashMap<PathBuf, gix::ObjectId>> {
    let mut files = HashMap::new();
    for r in b
        .run(&["ls-tree", "-rz", id], &[])?
        .split(|v| *v == 0)
        .filter(|r| !r.is_empty())
    {
        let (meta, p) = r.split_at(r.iter().position(|v| *v == 9).ok_or(Issue::Unsafe)?);
        let sha = meta
            .strip_prefix(b"100644 blob ")
            .or_else(|| meta.strip_prefix(b"100755 blob "))
            .ok_or(Issue::Unsafe)?;
        let path = native(&p[1..])?;
        if files.len() >= 20000
            || path
                .components()
                .any(|v| !matches!(v, std::path::Component::Normal(_)))
            || files
                .insert(
                    path,
                    gix::ObjectId::from_hex(sha).map_err(|_| Issue::Unsafe)?,
                )
                .is_some()
        {
            return Err(Issue::Unsafe);
        }
    }
    Ok(files)
}
pub(super) fn verify_files(b: &Backend, m: &Member, i: &Inspection, c: &Cancel) -> Result<()> {
    let admin = &i.location.git_dir;
    let namespace = crate::branches::advanced::recovery_namespace(admin);
    if !b
        .run(
            &[
                "for-each-ref",
                "--count=1",
                "--format=%(objectname)",
                &namespace,
            ],
            &[],
        )?
        .is_empty()
    {
        return Err(Issue::Unsafe);
    }
    for entry in fs::read_dir(admin)? {
        let entry = entry?;
        if !matches!(
            entry.file_name().to_str(),
            Some(
                "HEAD"
                    | "ORIG_HEAD"
                    | "commondir"
                    | "gitdir"
                    | "index"
                    | "logs"
                    | "refs"
                    | "COMMIT_EDITMSG"
                    | "FETCH_HEAD"
            )
        ) || entry.file_type()?.is_symlink()
        {
            return Err(Issue::Unsafe);
        }
    }
    for sub in ["refs", "logs"] {
        let p = admin.join(sub);
        if present(&p)? {
            for e in fs::read_dir(p)? {
                let e = e?;
                if sub != "logs" || e.file_name() != "HEAD" || !e.file_type()?.is_file() {
                    return Err(Issue::Unsafe);
                }
            }
        }
    }
    let mut files = tree(b, m.head.as_deref().ok_or(Issue::Unsafe)?)?;
    let mut dirs = HashSet::new();
    for p in files.keys() {
        dirs.extend(p.ancestors().skip(1).map(Path::to_owned));
    }
    let mut todo = vec![PathBuf::new()];
    let mut total = 0;
    while let Some(dir) = todo.pop() {
        for e in fs::read_dir(m.root.join(&dir))? {
            c.check()?;
            let e = e?;
            let p = dir.join(e.file_name());
            if p == Path::new(".git") {
                continue;
            }
            let ty = e.file_type()?;
            if ty.is_dir() && dirs.remove(&p) {
                todo.push(p);
                continue;
            }
            if !ty.is_file() {
                return Err(Issue::Unsafe);
            }
            let expected = files.remove(&p).ok_or(Issue::Unsafe)?;
            let size = e.metadata()?.len();
            total += size;
            if size > 16 << 20 || total > 256 << 20 {
                return Err(Issue::Unsafe);
            }
            let bytes = fs::read(e.path())?;
            if gix::objs::compute_hash(gix::hash::Kind::Sha1, gix::object::Kind::Blob, &bytes)
                .map_err(|_| Issue::Unsafe)?
                != expected
            {
                return Err(Issue::Unsafe);
            }
        }
    }
    if !files.is_empty() {
        return Err(Issue::Unsafe);
    }
    Ok(())
}

// Git repair can also update other administrative links. Admit one provable
// relocation only, from a healthy primary checkout with no hidden entries.
pub(super) fn repair(f: &Family, m: &Member, to: &Path, c: &Cancel) -> Result<Inspection> {
    let common = &f.snap.location.common_dir;
    if f.snap.location.kind != Kind::WorkingTree
        || m.main
        || m.lock.is_some()
        || m.prunable.is_none()
        || present(&m.root)?
        || !to.is_absolute()
        || to.to_string_lossy().chars().any(char::is_control)
        || f.entries
            .iter()
            .any(|v| to.starts_with(&v.root) || v.root.starts_with(to))
        || to.starts_with(common)
    {
        return Err(Issue::Unsafe);
    }
    let parent = to.parent().ok_or(Issue::Destination)?;
    if !matches!(crate::discover(parent, c), Err(crate::Error::NotRepository)) {
        return Err(Issue::Destination);
    }
    let mut ids = HashSet::new();
    for other in f.entries.iter().filter(|v| !v.main && v.root != m.root) {
        let loc = f.inspect(&other.root, c)?.location;
        ids.insert(loc.git_dir);
    }
    let mut moved = m.clone();
    moved.root = to.into();
    moved.prunable = None;
    let i = inspect_at(&moved, common, &m.root, c)?;
    if !ids.insert(i.location.git_dir.clone()) {
        return Err(Issue::Invalid);
    }
    for d in fs::read_dir(common.join("worktrees"))? {
        if !ids.remove(&d?.path()) {
            return Err(Issue::Invalid);
        }
    }
    if !ids.is_empty() {
        return Err(Issue::Invalid);
    }
    Ok(i)
}
