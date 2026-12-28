use crate::{Error, Location, Result};
use notify::{Config, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use std::{
    path::Path,
    sync::{
        Arc,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    Files,
    Full,
    Unavailable,
}

/// Only a single dirty flag crosses threads. No event queue or unbounded backlog.
pub struct Monitor {
    _watcher: RecommendedWatcher,
    signals: Arc<AtomicU8>,
    pending: Batch,
}
#[derive(Default)]
struct Batch {
    flags: u8,
    first: Option<Instant>,
    last: Option<Instant>,
}
impl Batch {
    fn poll(&mut self, bits: u8, now: Instant) -> Option<Refresh> {
        if bits != 0 {
            self.flags |= bits;
            self.first.get_or_insert(now);
            self.last = Some(now);
        }
        if now.duration_since(self.last?) < Duration::from_millis(160)
            && now.duration_since(self.first?) < Duration::from_secs(1)
        {
            return None;
        }
        let flags = std::mem::take(self).flags;
        Some(if flags & 4 != 0 {
            Refresh::Unavailable
        } else if flags & 2 != 0 {
            Refresh::Full
        } else {
            Refresh::Files
        })
    }
}
fn classify(loc: &Location, path: &Path) -> u8 {
    for base in [&loc.git_dir, &loc.common_dir] {
        if let Ok(rel) = path.strip_prefix(base) {
            if rel.starts_with("objects") || rel.starts_with("logs") || rel.starts_with("hooks") {
                return 0;
            }
            return 2;
        }
    }
    if path.ends_with(".git") || path.ends_with(".gitmodules") {
        2
    } else {
        1
    }
}
impl Monitor {
    pub fn start(loc: &Location) -> Result<Self> {
        let signals = Arc::new(AtomicU8::new(0));
        let sender = signals.clone();
        let location = loc.clone();
        let mut watcher = RecommendedWatcher::new(
            move |event: notify::Result<notify::Event>| {
                let bits = match event {
                    Err(_) => 4,
                    Ok(e) if e.need_rescan() || e.paths.is_empty() => 2,
                    Ok(e) if matches!(e.kind, EventKind::Access(_)) => 0,
                    Ok(e) => e
                        .paths
                        .iter()
                        .fold(0, |acc, p| acc | classify(&location, p)),
                };
                if bits != 0 {
                    sender.fetch_or(bits, Ordering::Release);
                }
            },
            Config::default().with_follow_symlinks(false),
        )
        .map_err(|_| Error::Watcher)?;
        let mut roots = Vec::new();
        for path in loc.worktree.iter().chain([&loc.common_dir, &loc.git_dir]) {
            if roots.iter().any(|root: &&Path| path.starts_with(root)) {
                continue;
            }
            watcher
                .watch(path, RecursiveMode::Recursive)
                .map_err(|_| Error::Watcher)?;
            roots.push(path.as_path())
        }
        Ok(Self {
            _watcher: watcher,
            signals,
            pending: Batch::default(),
        })
    }
    /// Non-blocking. Poll about ten times a second while open.
    pub fn poll(&mut self) -> Option<Refresh> {
        self.pending
            .poll(self.signals.swap(0, Ordering::AcqRel), Instant::now())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coalesces_and_bounds_latency() {
        let mut b = Batch::default();
        let t = Instant::now();
        assert_eq!(b.poll(1, t), None);
        assert_eq!(b.poll(2, t + Duration::from_millis(100)), None);
        assert_eq!(
            b.poll(0, t + Duration::from_millis(270)),
            Some(Refresh::Full)
        );
        assert_eq!(b.poll(0, t + Duration::from_millis(500)), None);
        b.poll(1, t);
        assert_eq!(b.poll(1, t + Duration::from_secs(1)), Some(Refresh::Files));
    }
}
