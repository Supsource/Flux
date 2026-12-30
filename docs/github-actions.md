# GitHub Actions in Flux

Open Cmd/Ctrl+Shift+P → Accounts → Browse, select a GitHub.com repository, then Actions. Select the intended identity first. The header shows the repository and login. A saved link or a local history selection never grants access. Closing the view invalidates the job generation. Flux never starts monitoring at launch.

## Investigation

- Runs lists the latest reported attempt per run. Open Workflows for a workflow-specific list. Filter the current page with / and use R with panel focus to refresh. First-party REST lists use up to 20 records at a time. Next follows the presence of the provider next relation using a locally constructed page number. Moving data can shift page boundaries.
- Open a run for its event, branch, actor, time, head SHA and previous attempt. Jobs use the exact run attempt endpoint. Matrix variants remain separate provider jobs. Steps show provider numbers, times and conclusions. Ordering and overlapping timestamps cannot establish dependency edges. Flux draws no speculative graph.
- Inspect workflow file reads a simple .github/workflows YAML filename at the run head through the [Contents API](https://docs.github.com/en/rest/repos/contents). This file may differ from the executed workflow, especially for forks and reusable workflows. No parsing of expressions or execution occurs.
- Completed jobs offer [log inspection](workflow-logs.md). For [annotations](https://docs.github.com/en/rest/checks/runs#list-check-run-annotations), Flux extracts a numeric check identifier only from the exact repository API prefix and verifies the check head before displaying the path, line and message. A missing result is inconclusive.
- From Pull requests → Checks look for runs by exact PR head SHA. GitHub may instead test a synthetic merge. A run can open the full commit in local history with a matching active account/repository link. Missing commits stay missing. Flux does not fetch, switch repositories or check out to investigate.
- Artifacts belong to runs, potentially across attempts. [Deployments](https://docs.github.com/en/rest/deployments/deployments) shows environment, ref, SHA and creation time only. Approval, runner administration, secrets and deployment controls are excluded.

## Operations

Use Open on GitHub for dispatch. Flux cannot yet establish the effective trigger schema and input constraints for arbitrary workflows. The browser can use a different account. There is no native dispatch, local workflow execution, automatic rerun or scheduled polling.

For write-capable repositories, review rerunning all jobs on a completed run, retrying failed jobs on a failed run, or cancelling a queued, waiting or in-progress run. Rerunning can execute remote code, use secrets available to the workflow, incur charges or deploy. Cancellation can leave external effects. Review the account, repository, SHA and attempt. The service verifies the latest run before review and again before sending. GitHub acts on a run ID, so there is still a race between verification and submission.

Flux reserves a durable receipt before sending. Both rerun variants share one reservation per run attempt. Cancellation is separate. HTTP 201 for rerun or 202 for cancel acknowledges a request. Refresh runs and inspect the actual new attempt or terminal state. A lost reply leaves the reservation in place. Inspect GitHub directly before further action. There is no unattended retry, receipt expiration or automated adjudication of ambiguous results.

## Implementation and evidence

flux_auth::Service::deliver takes a pulls::Project, delivery::Task and Cancel. Route describes bounded reads. Page carries rows, navigation choices, optional log lines or an opaque review Plan. The desktop keeps at most 16 back routes, a current page and editor state. Navigation can refetch data. The account writer serializes requests. Jobs use GPUI workers and weak generation-checked updates. Cancellation is cooperative between exchanges. Network calls already in progress can finish.

See [workflow discovery](https://docs.github.com/en/rest/actions/workflows), [runs](https://docs.github.com/en/rest/actions/workflow-runs), [jobs](https://docs.github.com/en/rest/actions/workflow-jobs) and [setup](github-app-setup.md). Native [runs](screenshots/delivery-runs.png), [filter](screenshots/delivery-filtered.png) and [job](screenshots/delivery-job.png) captures use synthetic provider fixtures. Live installation policy and actual execution remain unverified.
