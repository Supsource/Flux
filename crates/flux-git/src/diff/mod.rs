//! Read-only, bounded comparisons. All functions that inspect a repository run on workers.
pub(crate) mod endpoints;
pub mod syntax;
mod text;
use crate::{Cancel, Change, Error, Identity, ObjectId, Repository, Result, Snapshot};
pub use endpoints::working_file;
use std::{io::Cursor, path::PathBuf};
pub use text::*;

pub const MAX_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_LINES: usize = 80_000;
pub const MAX_LINE: usize = 16 * 1024;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Comparison {
    Staged,
    Unstaged,
    #[default]
    Combined,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub identity: Identity,
    pub generation: u64,
    pub path: PathBuf,
    pub comparison: Comparison,
    pub ignore_space: bool,
}
impl Request {
    pub fn new(s: &Snapshot, path: PathBuf, comparison: Comparison, ignore_space: bool) -> Self {
        Self {
            identity: s.location.id.clone(),
            generation: s.generation,
            path,
            comparison,
            ignore_space,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endpoint {
    Commit,
    Head,
    Index,
    Worktree,
}
#[derive(Debug)]
pub struct Metadata {
    pub(crate) digest: Option<[u8; 32]>,
    pub endpoint: Endpoint,
    pub path: PathBuf,
    pub id: Option<ObjectId>,
    pub mode: Option<u32>,
    pub size: Option<u64>,
}
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Limit {
    Bytes,
    Lines,
    LongLine,
    Image,
}
#[derive(Debug)]
pub enum Body {
    Text(Text),
    Binary,
    Images([Option<image::RgbaImage>; 2]),
    UnsupportedEncoding,
    Conflict,
    Submodule,
    Limited(Limit),
    Unavailable,
}
#[derive(Debug)]
pub struct ComparisonResult {
    pub request: Request,
    pub files: [Metadata; 2],
    pub changes: [Change; 2],
    pub body: Body,
}

impl Repository {
    pub fn compare(&self, s: &Snapshot, request: Request, c: &Cancel) -> Result<ComparisonResult> {
        c.check()?;
        if request.identity != self.location().id
            || s.location.id != request.identity
            || s.generation != request.generation
        {
            return Err(Error::Changed);
        }
        let list = s
            .status
            .as_ref()
            .and_then(|v| v.files.as_ref())
            .ok_or(Error::Unsupported)?;
        let i = list
            .binary_search_by(|f| f.path.cmp(&request.path))
            .map_err(|_| Error::Changed)?;
        let file = &list[i];
        let (from, to) = match request.comparison {
            Comparison::Staged => (Endpoint::Head, Endpoint::Index),
            Comparison::Unstaged => (Endpoint::Index, Endpoint::Worktree),
            Comparison::Combined => (Endpoint::Head, Endpoint::Worktree),
        };
        let path = &request.path;
        let original = if from == Endpoint::Head {
            file.original.as_ref().unwrap_or(path)
        } else {
            path
        };
        let meta = |endpoint, path: &PathBuf| Metadata {
            digest: None,
            endpoint,
            path: path.clone(),
            id: None,
            mode: None,
            size: None,
        };
        let mut files = [meta(from, original), meta(to, path)];
        let changes = [file.index, file.worktree];
        let body = if changes.contains(&Change::Conflict) {
            Body::Conflict
        } else {
            let repo = self.inner.to_thread_local();
            let start = repo.head()?.id().map(|id| id.to_string());
            if start.as_deref() != s.metadata.head.commit().map(|commit| commit.id.0.as_str()) {
                return Err(Error::Changed);
            }
            let index = repo.index_or_empty()?;
            let left = endpoints::load(&repo, &index, &mut files[0], file, c)?;
            let right = endpoints::load(&repo, &index, &mut files[1], file, c)?;
            use sha2::{Digest, Sha256};
            for (m, b) in files.iter_mut().zip([&left, &right]) {
                if let Some(b) = b {
                    m.digest = Some(Sha256::digest(b).into())
                }
            }
            c.check()?;
            if repo.head()?.id().map(|id| id.to_string()) != start {
                return Err(Error::Changed);
            }
            if files.iter().any(|m| m.mode == Some(0o160000)) {
                Body::Submodule
            } else if files
                .iter()
                .any(|m| m.size.is_some_and(|n| n > MAX_BYTES as u64))
            {
                Body::Limited(Limit::Bytes)
            } else if let (Some(a), Some(b)) = (left, right) {
                compute(a, b, request.ignore_space, c)?
            } else {
                Body::Unavailable
            }
        };
        c.check()?;
        Ok(ComparisonResult {
            request,
            files,
            changes,
            body,
        })
    }
}

pub fn compute(a: Vec<u8>, b: Vec<u8>, ignore_space: bool, c: &Cancel) -> Result<Body> {
    c.check()?;
    if a.len().max(b.len()) > MAX_BYTES {
        return Ok(Body::Limited(Limit::Bytes));
    }
    let fmt = |data: &[u8]| {
        // The two-byte BMP signature is a common prefix in ordinary source files.
        if data.starts_with(b"BM") && !data.contains(&0) && std::str::from_utf8(data).is_ok() {
            return None;
        }
        image::guess_format(data).ok().filter(|f| {
            matches!(
                f,
                image::ImageFormat::Png
                    | image::ImageFormat::Jpeg
                    | image::ImageFormat::WebP
                    | image::ImageFormat::Bmp
                    | image::ImageFormat::Gif
            )
        })
    };
    if fmt(&a).is_some() || fmt(&b).is_some() {
        let mut images = [None, None];
        for (slot, bytes) in images.iter_mut().zip([&a, &b]) {
            c.check()?;
            if bytes.is_empty() {
                continue;
            }
            let Some(format) = fmt(bytes) else {
                return Ok(Body::Binary);
            };
            let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
            let mut limits = image::Limits::default();
            limits.max_image_width = Some(4096);
            limits.max_image_height = Some(4096);
            limits.max_alloc = Some(48 * 1024 * 1024);
            reader.limits(limits.clone());
            let Ok((w, h)) = reader.into_dimensions() else {
                return Ok(Body::Limited(Limit::Image));
            };
            if u64::from(w) * u64::from(h) > 4_194_304 || w > 4096 || h > 4096 {
                return Ok(Body::Limited(Limit::Image));
            }
            let mut reader = image::ImageReader::with_format(Cursor::new(bytes), format);
            reader.limits(limits);
            let Ok(img) = reader.decode() else {
                return Ok(Body::Limited(Limit::Image));
            };
            *slot = Some(img.into_rgba8());
        }
        return Ok(Body::Images(images));
    }
    let binary = |data: &[u8]| {
        data.contains(&0)
            || data
                .iter()
                .filter(|&&b| matches!(b,1..=8|14..=26|28..=31))
                .take(32)
                .count()
                > data.len().min(300) / 10
    };
    if binary(&a) || binary(&b) {
        return Ok(Body::Binary);
    }
    let (Ok(a), Ok(b)) = (String::from_utf8(a), String::from_utf8(b)) else {
        return Ok(Body::UnsupportedEncoding);
    };
    text::compare_text(a, b, ignore_space, c)
}
