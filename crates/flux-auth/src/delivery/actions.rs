use super::*;
impl Run {
    fn parse(v: &Value, repository: u64) -> Result<Self> {
        let sha = text(v, "head_sha")?;
        if !oid(sha) || v["repository"]["id"] != repository {
            return Err(Error::Mismatch);
        }
        Ok(Self {
            repository,
            id: number(v, "id")?,
            workflow: number(v, "workflow_id")?,
            attempt: number(v, "run_attempt")?,
            sha: sha.into(),
            status: text(v, "status")?.into(),
            conclusion: v["conclusion"].as_str().map(String::from),
        })
    }
    fn url(&self) -> String {
        format!("actions/runs/{}/attempts/{}", self.id, self.attempt)
    }
    fn state(&self) -> &str {
        self.conclusion.as_deref().unwrap_or(&self.status)
    }
    fn permits(&self, k: Control) -> bool {
        match k {
            Control::Cancel => matches!(self.status.as_str(), "queued" | "in_progress" | "waiting"),
            Control::Failed => {
                self.status == "completed" && self.conclusion.as_deref() == Some("failure")
            }
            Control::Rerun => self.status == "completed",
        }
    }
    fn job(&self, v: &Value) -> Result<u64> {
        if v["run_id"] != self.id || v["run_attempt"] != self.attempt || v["head_sha"] != self.sha {
            return Err(Error::Mismatch);
        }
        number(v, "id")
    }
}
impl Session<'_> {
    fn attempt(&self, r: &Run) -> Result<Value> {
        let v: Value = self.get(r.url())?;
        let observed = Run::parse(&v, self.project.repository)?;
        if observed.id != r.id
            || observed.workflow != r.workflow
            || observed.attempt != r.attempt
            || observed.sha != r.sha
            || observed.repository != r.repository
        {
            return Err(Error::Changed);
        }
        Ok(v)
    }
    pub(super) fn actions(&self, route: Route, n: u16, writer: bool) -> Result<Page> {
        let p = self.project;
        match route {
            Route::Rules => {
                let mut page = Page::new(
                    "Rulesets",
                    "Visible rulesets only. This list cannot establish whether a change is allowed.",
                );
                let v = self.batch("rulesets", n, &mut page)?;
                for rule in rows(&v, 20)? {
                    page.row(
                        text(rule, "name")?,
                        format!(
                            "{} · {} · {}",
                            label(rule, "target"),
                            label(rule, "enforcement"),
                            label(rule, "source_type")
                        ),
                        None,
                    )
                }
                page.web(p, "settings/rules");
                Ok(page)
            }
            Route::Definition(r) => {
                let v = self.attempt(&r)?;
                let path = text(&v, "path")?;
                let name = path
                    .strip_prefix(".github/workflows/")
                    .ok_or(Error::Response)?;
                if !(name.ends_with(".yaml") || name.ends_with(".yml"))
                    || !name
                        .bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
                {
                    return Err(Error::Response);
                }
                check(self.c)?;
                let data = self.service.http.send(Request::Definition(
                    self.token,
                    format!("repos/{}/contents/{path}?ref={}", p.name, r.sha),
                ))?;
                let mut page = Page::new(
                    "Workflow file",
                    format!(
                        "{path} · head {} · may differ from the executed revision",
                        r.sha
                    ),
                );
                page.logs = Some(Arc::new(log_lines(&data)?));
                Ok(page)
            }
            Route::Annotations(r, id) => {
                let j: Value = self.get(format!("actions/jobs/{id}"))?;
                if r.repository != p.repository || r.job(&j)? != id {
                    return Err(Error::Mismatch);
                }
                let prefix = format!("https://api.github.com/repos/{}/check-runs/", p.name);
                let check = text(&j, "check_run_url")?
                    .strip_prefix(&prefix)
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or(Error::Mismatch)?;
                let actual: Value = self.get(format!("check-runs/{check}"))?;
                if actual["id"] != check || actual["head_sha"] != r.sha {
                    return Err(Error::Changed);
                }
                let mut page = Page::new("Check annotations", format!("Job {id} · {}", r.sha));
                let v = self.batch(&format!("check-runs/{check}/annotations"), n, &mut page)?;
                for a in rows(&v, 20)? {
                    page.row(
                        format!(
                            "{} · {}:{}",
                            label(a, "annotation_level"),
                            text(a, "path")?,
                            number(a, "start_line")?
                        ),
                        text(a, "message")?,
                        None,
                    )
                }
                Ok(page)
            }
            Route::Workflows => {
                let mut page = Page::new(
                    "Workflows",
                    "Choose a workflow to inspect its runs. Dispatch and definition review are available on GitHub.",
                );
                let v = self.batch("actions/workflows", n, &mut page)?;
                for w in rows(&v["workflows"], 20)? {
                    let id = number(w, "id")?;
                    page.visit(
                        text(w, "name")?,
                        format!("{}   ·   {}", text(w, "state")?, text(w, "path")?),
                        Route::Runs(Some(id), None),
                    )
                }
                page.web(p, "actions");
                Ok(page)
            }
            Route::Runs(w, sha) => {
                let mut path = w.map_or("actions/runs".into(), |id| {
                    format!("actions/workflows/{id}/runs")
                });
                if let Some(id) = &sha {
                    if !oid(id) {
                        return Err(Error::Mismatch);
                    }
                    path.push_str(&format!("?head_sha={id}"))
                }
                let mut page = Page::new(
                    "Workflow runs",
                    sha.as_ref()
                        .map_or("Latest reported attempts · refresh manually".into(), |id| {
                            format!("Exact head {id} · synthetic merge commits can differ")
                        }),
                );
                let v = self.batch(&path, n, &mut page)?;
                for item in rows(&v["workflow_runs"], 20)? {
                    let r = Run::parse(item, p.repository)?;
                    if w.is_some_and(|id| id != r.workflow)
                        || sha.as_ref().is_some_and(|id| id != &r.sha)
                    {
                        return Err(Error::Mismatch);
                    }
                    page.visit(
                        format!(
                            "{}   ·   {}   #{}",
                            r.state(),
                            label(item, "name"),
                            number(item, "run_number")?
                        ),
                        format!(
                            "{}   ·   {}   ·   {:.10}   ·   attempt {}   ·   {}",
                            label(item, "event"),
                            label(item, "head_branch"),
                            r.sha,
                            r.attempt,
                            label(item, "created_at")
                        ),
                        Route::Attempt(r),
                    )
                }
                page.web(p, "actions");
                Ok(page)
            }
            Route::Attempt(old) => {
                let v = self.attempt(&old)?;
                let r = Run::parse(&v, p.repository)?;
                let mut page = Page::new(
                    format!(
                        "{}   ·   #{}   ·   {}",
                        label(&v, "name"),
                        number(&v, "run_number")?,
                        r.state()
                    ),
                    format!(
                        "{}\n{}   ·   {}   ·   @{}   ·   {}\n{}",
                        label(&v, "display_title"),
                        label(&v, "event"),
                        label(&v, "head_branch"),
                        label(&v["actor"], "login"),
                        label(&v, "run_started_at"),
                        r.sha
                    ),
                );
                page.visit(
                    "Jobs and steps",
                    format!(
                        "Attempt {} · execution order does not imply dependencies",
                        r.attempt
                    ),
                    Route::Jobs(r.clone()),
                );
                page.visit(
                    "Artifacts",
                    "Run-wide · may include other attempts",
                    Route::Artifacts(r.clone()),
                );
                page.row(
                    "Find commit in local history",
                    "Requires matching active repository",
                    Some(Choice::History(r.sha.clone())),
                );
                if v["path"]
                    .as_str()
                    .is_some_and(|s| s.starts_with(".github/workflows/"))
                {
                    page.visit(
                        "Inspect workflow file",
                        "Read at run head · no script execution",
                        Route::Definition(r.clone()),
                    );
                }
                if r.attempt > 1 {
                    let mut earlier = r.clone();
                    earlier.attempt -= 1;
                    page.visit(
                        "Previous attempt",
                        earlier.attempt.to_string(),
                        Route::Attempt(earlier),
                    )
                }
                if writer {
                    for k in [Control::Failed, Control::Rerun, Control::Cancel] {
                        if r.permits(k) {
                            page.row(
                                k.label(),
                                "Review on GitHub Actions…",
                                Some(Choice::Control(r.clone(), k)),
                            )
                        }
                    }
                }
                page.web(p, &r.url());
                Ok(page)
            }
            Route::Jobs(r) => {
                self.attempt(&r)?;
                let mut page = Page::new(
                    format!("Jobs   ·   attempt {}", r.attempt),
                    format!("Run {}   ·   {}", r.id, r.sha),
                );
                let v = self.batch(&format!("{}/jobs", r.url()), n, &mut page)?;
                for j in rows(&v["jobs"], 20)? {
                    let id = r.job(j)?;
                    page.visit(
                        text(j, "name")?,
                        format!(
                            "{}   ·   {} → {}",
                            j["conclusion"].as_str().unwrap_or(label(j, "status")),
                            label(j, "started_at"),
                            label(j, "completed_at")
                        ),
                        Route::Job(r.clone(), id),
                    )
                }
                Ok(page)
            }
            Route::Job(ref r, id) | Route::Logs(ref r, id) => {
                let j: Value = self.get(format!("actions/jobs/{id}"))?;
                if r.repository != p.repository || r.job(&j)? != id {
                    return Err(Error::Changed);
                }
                let mut page = Page::new(
                    text(&j, "name")?,
                    format!("Run {}   ·   attempt {}   ·   job {}", r.id, r.attempt, id),
                );
                if matches!(route, Route::Logs(..)) {
                    if j["status"] != "completed" {
                        return Err(Error::Changed);
                    }
                    let data = self.bytes(format!("actions/jobs/{id}/logs"), 4 * 1024 * 1024)?;
                    page.logs = Some(Arc::new(log_lines(&data)?));
                    return Ok(page);
                }
                for step in rows(&j["steps"], 256)? {
                    page.row(
                        format!(
                            "{}   ·   {}",
                            step["conclusion"].as_str().unwrap_or(label(step, "status")),
                            text(step, "name")?
                        ),
                        format!(
                            "Step {}   ·   {} → {}",
                            number(step, "number")?,
                            label(step, "started_at"),
                            label(step, "completed_at")
                        ),
                        None,
                    )
                }
                if j["check_run_url"].is_string() {
                    page.visit(
                        "Check annotations",
                        "Reported file and line locations",
                        Route::Annotations(r.clone(), id),
                    );
                }
                if j["status"] == "completed" {
                    page.visit(
                        "Open job log",
                        "Potentially sensitive · memory only · up to 4 MiB",
                        Route::Logs(r.clone(), id),
                    )
                }
                page.web(p, &format!("actions/runs/{}/job/{id}", r.id));
                Ok(page)
            }
            Route::Artifacts(r) => {
                self.attempt(&r)?;
                let mut page = Page::new(
                    "Run artifacts",
                    "Choose a folder to save a ZIP. Flux never extracts downloaded content.",
                );
                let v = self.batch(&format!("actions/runs/{}/artifacts", r.id), n, &mut page)?;
                for a in rows(&v["artifacts"], 20)? {
                    page.file(a, p.repository, r.id, true)?
                }
                Ok(page)
            }
            Route::Deployments => {
                let mut page = Page::new(
                    "Deployments",
                    "Read only · deployment records do not establish current status.",
                );
                let v = self.batch("deployments", n, &mut page)?;
                for a in rows(&v, 20)? {
                    page.row(
                        text(a, "environment")?,
                        format!(
                            "{}   ·   {}   ·   {}",
                            label(a, "ref"),
                            label(a, "sha"),
                            label(a, "created_at")
                        ),
                        None,
                    )
                }
                Ok(page)
            }
            _ => Err(Error::Response),
        }
    }
    pub(super) fn control(&self, r: &Run, k: Control, send: bool) -> Result<Page> {
        let path = format!("actions/runs/{}", r.id);
        let v: Value = self.get(path.clone())?;
        if Run::parse(&v, self.project.repository)? != *r || !r.permits(k) {
            return Err(Error::Changed);
        }
        if !send {
            let mut page = Page::new(
                k.label(),
                format!(
                    "{} · run {} · attempt {} · {}\n{} · {}\n{}\nReruns execute repository code remotely and can incur costs or deploy. Cancellation can leave partial effects. GitHub acts on the current run. Its state can change after review.",
                    label(&v, "name"),
                    r.id,
                    r.attempt,
                    r.state(),
                    label(&v, "event"),
                    label(&v, "head_branch"),
                    r.sha
                ),
            );
            page.review(self.project, Mutation::Run(r.clone(), k));
            return Ok(page);
        }
        let (suffix, verb) = match k {
            Control::Cancel => ("cancel", Verb::CancelRun),
            Control::Failed => ("rerun-failed-jobs", Verb::Rerun),
            Control::Rerun => ("rerun", Verb::Rerun),
        };
        // A lost rerun response must also block the other rerun variant.
        let key = json!({"kind":"run","number":r.id,"attempt":r.attempt,"head":r.sha});
        let fingerprint = serde_json::to_vec(&("actions", r.id, r.attempt, k == Control::Cancel))
            .map_err(metadata)?;
        self.reserved(k.label(), &key, &fingerprint, || {
            self.call(
                format!("{path}/{suffix}"),
                Some((verb, json!({}))),
                &mut PageInfo::default(),
            )
        })?;
        let mut page = Page::new(
            "Request accepted",
            "GitHub accepted the request. Completion remains unverified. Refresh runs to check the latest attempt.",
        );
        page.visit(
            "Inspect workflow runs",
            "Check the attempt and result",
            Route::Runs(Some(r.workflow), None),
        );
        Ok(page)
    }
}
