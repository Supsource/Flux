use super::*;
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Order {
    From(usize),
    Earlier(usize),
    Later(usize),
    Base(String),
    /// Advance the preceding member by exactly one existing first-parent commit.
    Promote(usize),
}
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    id: u64,
    order: Order,
    checkout: PathBuf,
    time: u64,
    inputs: BTreeMap<String, String>,
    answers: BTreeMap<String, String>,
    draft: Option<(String, String)>,
}
impl Draft {
    pub fn stack(&self) -> u64 {
        self.id
    }
}
#[derive(PartialEq, Eq)]
pub struct Plan {
    draft: Draft,
    record: Record,
    pause: Option<Pause>,
    mapping: Vec<(String, String)>,
    sharing: Vec<String>,
    revision: u64,
}
impl Plan {
    pub fn record(&self) -> &Record {
        &self.record
    }
    pub fn sharing(&self) -> &[String] {
        &self.sharing
    }
    pub fn mapping(&self) -> &[(String, String)] {
        &self.mapping
    }
    pub fn pause(&self) -> Option<&Pause> {
        self.pause.as_ref()
    }
    pub fn text(&self) -> Option<&str> {
        let p = self.pause()?;
        Some(
            self.draft
                .draft
                .as_ref()
                .filter(|(k, _)| k == &p.key)
                .map_or(&p.result, |(_, v)| v),
        )
    }
    pub fn stack(&self) -> u64 {
        self.draft.id
    }
    pub fn answer(&self, v: String) -> Result<Draft> {
        let p = self.pause().ok_or(Issue::Missing)?;
        if !crate::conflict::supported(v.as_bytes()) || crate::conflict::markers(&v) {
            return Err(Issue::Conflict);
        }
        let mut draft = self.draft.clone();
        draft.answers.insert(p.key.clone(), v);
        draft.draft = None;
        Ok(draft)
    }
}
fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Issue::History)?
        .as_secs())
}
impl Workspace {
    fn stack(&self, id: u64) -> Result<&Stack> {
        self.stacks()
            .iter()
            .find(|s| s.id == id)
            .ok_or(Issue::Missing)
    }
    fn inputs(&self, id: u64, order: &Order) -> Result<BTreeMap<String, String>> {
        let s = self.stack(id)?;
        let mut refs = BTreeMap::new();
        for r in s.nodes.iter().map(|n| &n.reference).chain([&s.base]) {
            refs.insert(r.clone(), self.tip(r)?.into());
        }
        if let Order::Base(base) = order {
            refs.insert(base.clone(), self.tip(base)?.into());
        }
        Ok(refs)
    }
    pub fn draft(&self, id: u64, order: Order) -> Result<Draft> {
        if self.checkpoint().is_some() {
            return Err(Failure::Recovery.into());
        }
        Ok(Draft {
            id,
            checkout: self.catalog.snap.location.git_dir.clone(),
            inputs: self.inputs(id, &order)?,
            order,
            time: now()?,
            answers: Default::default(),
            draft: None,
        })
    }
    pub fn preview(&self, draft: &Draft, c: &Cancel) -> Result<Plan> {
        self.current()?;
        let b = Backend::inspect(&self.catalog.snap, c)?;
        self.calculate(draft, &Sandbox::new(&b, true)?)
    }
    fn calculate(&self, d: &Draft, x: &Sandbox) -> Result<Plan> {
        let b = x.b;
        let c = &b.cancel;
        if self.pending().is_some() || self.book.history.len() >= 32 {
            return Err(Issue::RecoveryFull);
        }
        if d.checkout != b.loc.git_dir || d.inputs != self.inputs(d.id, &d.order)? {
            return Err(Failure::Stale.into());
        }
        self.catalog.fresh(b)?;
        if b.loc.common_dir.join("hooks/pre-rebase").try_exists()?
            || text(&b.run(&["config", "--local", "--name-only", "--list"], &[])?)?
                .lines()
                .any(|k| k.starts_with("filter."))
        {
            return Err(Failure::Unsupported.into());
        }
        let info = CommitInfo::read(&self.catalog.snap, c)?;
        if let Some(f) = info.policy {
            return Err(f.into());
        }
        if !info.committer.valid() {
            return Err(Failure::Identity.into());
        }
        let mut proposed = self.book.stacks.clone();
        let pos = proposed
            .iter()
            .position(|s| s.id == d.id)
            .ok_or(Issue::Missing)?;
        let s = &mut proposed[pos];
        let start = match &d.order {
            Order::Base(base) => {
                s.base = base.clone();
                0
            }
            Order::From(i) => *i,
            Order::Promote(i) if *i > 0 && *i < s.nodes.len() => 0,
            Order::Earlier(i) if *i > 0 && *i < s.nodes.len() => {
                s.nodes.swap(*i, *i - 1);
                *i - 1
            }
            Order::Later(i) if *i < s.nodes.len().saturating_sub(1) => {
                s.nodes.swap(*i, *i + 1);
                *i
            }
            _ => return Err(Issue::Missing),
        };
        validate_stacks(&proposed)?;
        let s = &mut proposed[pos];
        let mut parent = self.tip(s.parent(start).ok_or(Issue::Missing)?)?.to_owned();
        if start == 0 {
            s.recorded = parent.clone()
        }
        remote::pull::trees(b, &[&parent])?;
        let destination = parent.clone();
        let mut dest_tree = self.catalog.detail(&parent, c)?.tree;
        let mut changes = vec![];
        let mut mapping = vec![];
        let mut pause = None;
        let mut seen = HashSet::new();
        let id = self.book.revision + 1;
        let mut advance = None;
        'nodes: for n in s.nodes.iter_mut().skip(start) {
            let tip = self.tip(&n.reference)?.to_owned();
            let mut cursor = tip.clone();
            let mut range = vec![];
            // Walk only original single-parent edges. Never infer a fork from today's parent.
            while cursor != n.boundary {
                c.check()?;
                if seen.len() >= 16 || !seen.insert(cursor.clone()) {
                    return Err(Issue::Nonlinear);
                }
                let detail = self.catalog.detail(&cursor, c)?;
                let [prior] = detail.parents.as_slice() else {
                    return Err(Issue::Nonlinear);
                };
                let prior = prior.clone();
                if detail.signature
                    || detail.message.contains('\r')
                    || detail.author.contains('\u{fffd}')
                {
                    return Err(Failure::Unsupported.into());
                }
                rebase::check_message(&detail.message)?;
                range.push((cursor, detail));
                cursor = prior
            }
            if n.tip != n.boundary && !range.iter().any(|(sha, _)| sha == &n.tip) {
                return Err(Failure::Stale.into());
            }
            if let Order::Promote(i) = d.order {
                if n.boundary != parent || n.tip != tip {
                    return Err(Failure::Stale.into());
                }
                if n.id == self.stack(d.id)?.nodes[i].id {
                    if range.len() < 2 {
                        return Err(Failure::Selection.into());
                    }
                    advance = range.last().map(|(id, _)| id.clone());
                }
            }
            let mut prior_tree = self.catalog.detail(&n.boundary, c)?.tree;
            if n.boundary == parent {
                parent = tip.clone();
                dest_tree = self.catalog.detail(&tip, c)?.tree;
                n.tip = tip;
                continue;
            }
            // An advanced destination may already contain part of the replay range.
            // Even if its tree subsequently changed, never replay the same object twice.
            if let Some((first, _)) = range.last()
                && self.catalog.relation(first, &destination, c)?.only_left == 0
            {
                return Err(Failure::Selection.into());
            }
            n.boundary = parent.clone();
            for (source, detail) in range.into_iter().rev() {
                remote::pull::trees(b, &[&source, &detail.parents[0]])?;
                let tree = match x.merge(&prior_tree, &dest_tree, &detail.tree) {
                    Ok(t) => t,
                    Err(Issue::Conflict) => {
                        match rebase::resolve(x, &source, mapping.len(), &dest_tree, |k| {
                            d.answers.get(k).map(String::as_str)
                        })? {
                            Ok(t) => t,
                            Err(p) => {
                                pause = Some(p);
                                break 'nodes;
                            }
                        }
                    }
                    Err(e) => return Err(e),
                };
                if tree == dest_tree {
                    return Err(Failure::Empty.into());
                }
                let step = Step {
                    id: source.clone(),
                    tree: tree.clone(),
                    message: detail.message,
                    author: detail.author,
                };
                parent = publish::commit_at(x, &info, d.time, &step, &[&parent])?;
                mapping.push((source, parent.clone()));
                dest_tree = tree;
                prior_tree = detail.tree
            }
            n.tip = parent.clone();
            if tip != parent {
                changes.push(Change {
                    reference: n.reference.clone(),
                    old: tip,
                    new: parent.clone(),
                    backup: backup(id, changes.len()),
                })
            }
        }
        if let Order::Promote(i) = d.order {
            let new = advance.ok_or(Failure::Selection)?;
            s.nodes[i].boundary = new.clone();
            let previous = &mut s.nodes[i - 1];
            let old = std::mem::replace(&mut previous.tip, new.clone());
            changes.push(Change {
                reference: previous.reference.clone(),
                old,
                new,
                backup: backup(id, 0),
            });
        }
        let mut sharing = vec![];
        for x in &changes {
            let contains = !b
                .run(
                    &[
                        "for-each-ref",
                        "--count=1",
                        "--format=%(objectname)",
                        "--contains",
                        &x.old,
                        "refs/remotes/",
                    ],
                    &[],
                )?
                .is_empty();
            let entry = self.catalog.get(&x.reference).ok_or(Issue::Missing)?;
            let counts = if let Some(up) = self.catalog.get(&entry.upstream) {
                let r = self.catalog.relation(&entry.tip, &up.tip, c)?;
                format!("{} ahead · {} behind", r.only_left, r.only_right)
            } else if entry.upstream.is_empty() {
                "no upstream".into()
            } else {
                "upstream missing".into()
            };
            sharing.push(format!(
                "{} · {counts}",
                if contains {
                    "Tip in local remote history"
                } else {
                    "Publication unknown"
                }
            ));
        }
        let record = Record {
            id,
            time: d.time,
            before: self.book.stacks.clone(),
            after: proposed,
            changes,
            expected: d.inputs.clone(),
            published: false,
            checkout: b.loc.git_dir.clone(),
        };
        Ok(Plan {
            draft: d.clone(),
            record,
            pause,
            mapping,
            sharing,
            revision: self.book.revision,
        })
    }
    pub fn save_checkpoint(&self, plan: &Plan, text: Option<String>) -> Result<()> {
        let _lease = Lease::take(&self.catalog.snap.location)?;
        if self.pending().is_some()
            || plan.revision != self.book.revision
            || plan.record.before != self.book.stacks
            || plan.record.checkout != self.catalog.snap.location.git_dir
        {
            return Err(Failure::Stale.into());
        }
        let mut next = self.book.clone();
        next.revision += 1;
        let mut draft = plan.draft.clone();
        if let Some(text) = text {
            if text.len() > 512 * 1024 {
                return Err(Failure::OutputLimit.into());
            }
            draft.draft = Some((plan.pause().ok_or(Issue::Missing)?.key.clone(), text))
        }
        next.checkpoint = Some(draft);
        self.book.save(&self.file, &next)
    }
    pub fn abandon(&self) -> Result<()> {
        let _lease = Lease::take(&self.catalog.snap.location)?;
        if self.pending().is_some() || self.checkpoint().is_none() {
            return Err(Failure::Recovery.into());
        }
        let mut next = self.book.clone();
        next.revision += 1;
        next.checkpoint = None;
        self.book.save(&self.file, &next)
    }
    fn eligibility(&self, b: &Backend, r: &Record) -> Result<()> {
        self.catalog.fresh(b)?;
        let occupied = occupied(b)?;
        if r.changes.iter().any(|v| occupied.contains(&v.reference)) {
            return Err(Issue::Occupied);
        }
        let family = crate::worktrees::Family::discover(self.catalog.snap.clone(), &b.cancel)
            .map_err(|_| Issue::Occupied)?;
        if family.entries().len() > 32 {
            return Err(Failure::OutputLimit.into());
        }
        for m in family.entries() {
            if m.prunable.is_some()
                || m.bare
                || m.lock.is_some()
                || family
                    .inspect(&m.root, &b.cancel)
                    .map_err(|_| Issue::Occupied)?
                    .operation
                    .is_some()
            {
                return Err(Issue::Occupied);
            }
        }
        Ok(())
    }
    pub fn publish(&self, plan: &Plan, c: &Cancel) -> Result<()> {
        let _lease = Lease::take(&self.catalog.snap.location)?;
        if plan.pause.is_some() {
            return Err(Issue::Conflict);
        }
        let b = Backend::inspect(&self.catalog.snap, c)?;
        self.current()?;
        self.eligibility(&b, &plan.record)?;
        if self.calculate(&plan.draft, &Sandbox::new(&b, true)?)? != *plan {
            return Err(Failure::Stale.into());
        }
        let mut journal = self.book.clone();
        journal.revision += 1;
        if plan.record.changes.is_empty() {
            if plan.record.before == plan.record.after {
                return Err(Failure::Empty.into());
            }
            journal.stacks = plan.record.after.clone();
            journal.checkpoint = None;
            c.check()?;
            return self.book.save(&self.file, &journal);
        }
        journal.pending = Some(plan.record.clone());
        // Reserve enough space for the completed receipt before touching any refs.
        let mut completed = journal.clone();
        complete(&mut completed, true)?;
        if serde_json::to_vec(&completed)
            .map_err(|_| Failure::Recovery)?
            .len()
            > 8388608
        {
            return Err(Issue::RecoveryFull);
        }
        self.book.save(&self.file, &journal)?;
        let result = (|| -> Result<()> {
            let protection = plan
                .record
                .changes
                .iter()
                .map(|x| format!("create {} {}", x.backup, x.old))
                .collect::<Vec<_>>()
                .join("\n");
            let anchors = publish::prepare_ref(&b, &protection, "Flux stack protection", false)?;
            c.check()?;
            anchors.finish(true)?;
            verify_backups(&b, &plan.record)?;
            if self.calculate(&plan.draft, &Sandbox::new(&b, false)?)? != *plan {
                return Err(Failure::Stale.into());
            }
            let mut commands = vec![];
            for (reference, old) in &plan.draft.inputs {
                if let Some(x) = plan
                    .record
                    .changes
                    .iter()
                    .find(|v| &v.reference == reference)
                {
                    commands.push(format!("update {reference} {} {old}", x.new));
                    commands.push(format!("verify {} {old}", x.backup));
                } else {
                    commands.push(format!("verify {reference} {old}"))
                }
            }
            let tx = publish::prepare_ref(&b, &commands.join("\n"), "Flux restack", false)?;
            self.eligibility(&b, &plan.record)?;
            if Book::load(&self.file, &self.book.common)? != journal {
                return Err(Failure::Stale.into());
            }
            c.check()?;
            tx.finish(true)?;
            verify_backups(&b, &plan.record)?;
            for (name, old) in &plan.record.expected {
                let expected = plan
                    .record
                    .changes
                    .iter()
                    .find(|x| &x.reference == name)
                    .map_or(old, |x| &x.new);
                if read_ref(&b, name)? != *expected {
                    return Err(Issue::Uncertain);
                }
            }
            journal.save(&self.file, &completed)
        })();
        result.map_err(|_| Issue::Uncertain)
    }
    pub fn reconcile(&self, c: &Cancel) -> Result<bool> {
        let _lease = Lease::take(&self.catalog.snap.location)?;
        let b = Backend::inspect(&self.catalog.snap, c)?;
        let r = self.pending().ok_or(Issue::Missing)?;
        if r.before != self.book.stacks {
            return Err(Failure::Recovery.into());
        }
        let mut old = true;
        let mut new = true;
        for x in &r.changes {
            let tip = read_ref(&b, &x.reference)?;
            old &= tip == x.old;
            new &= tip == x.new
        }
        if old == new {
            return Err(Issue::Uncertain);
        }
        if new {
            for (name, expected) in &r.expected {
                if !r.changes.iter().any(|x| &x.reference == name)
                    && read_ref(&b, name)? != *expected
                {
                    return Err(Issue::Uncertain);
                }
            }
            verify_backups(&b, r)?
        }
        let mut next = self.book.clone();
        complete(&mut next, new)?;
        self.book.save(&self.file, &next)?;
        Ok(new)
    }
    pub fn recover(&self, id: u64, index: usize, name: String, c: &Cancel) -> Result<()> {
        self.current()?;
        let r = self
            .history()
            .iter()
            .chain(self.pending())
            .find(|r| r.id == id)
            .ok_or(Issue::Missing)?;
        let x = r.changes.get(index).ok_or(Issue::Missing)?;
        let b = Backend::inspect(&self.catalog.snap, c)?;
        if read_ref(&b, &x.backup)? != x.old {
            return Err(Failure::Recovery.into());
        }
        self.catalog.apply(
            &x.old,
            crate::branches::Edit::Create {
                name,
                track: false,
                switch: false,
            },
            c,
        )
    }
}
fn read_ref(b: &Backend, name: &str) -> Result<String> {
    Ok(
        text(&b.run(&["show-ref", "--verify", "--hash", name], &[])?)?
            .trim()
            .into(),
    )
}
pub(super) fn verify_backups(b: &Backend, r: &Record) -> Result<()> {
    for x in &r.changes {
        if read_ref(b, &x.backup)? != x.old {
            return Err(Failure::Recovery.into());
        }
    }
    Ok(())
}
fn complete(book: &mut Book, published: bool) -> Result<()> {
    let mut r = book.pending.take().ok_or(Failure::Recovery)?;
    r.published = published;
    if published {
        book.stacks = r.after.clone();
        book.checkpoint = None
    }
    book.history.push(r);
    book.revision += 1;
    Ok(())
}
