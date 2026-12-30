# Local tags

Use the Tags scope, `tags:fragment`, `tag:exact-name` or the existing branch manager's Tags filter. Select the decorated commit to inspect local refs. A lightweight tag points directly to a commit. An annotated tag points to a separate object containing tagger, timestamp, message and possibly signature material. The inspector displays the raw target, a preview and signature marker hints. Copy ID on the commit gives the peeled commit. No signature verification or signer trust is implied.

**Actions → New local tag** targets the selected full commit. Leave the message empty for a lightweight tag. A nonempty message uses the validated committer identity and UTC timestamp with Git mktag. Creation rejects configured tag signing requirements. Messages containing signature armor, NULs, only whitespace or over 64 KiB are refused. Flux has no signing workflow.

**Delete …** opens an explicit confirmation with the raw ID. Publication is local only. It does not delete remote tags. Save the ID separately before deleting if needed. Unreferenced objects can be collected. No durable undo is provided.

## Safety

Catalog::tag takes the common repository lease and rechecks snapshot, operation, index, hooks, config and refs. Names are bounded, checked with Git check-ref-format under refs/tags and rejected for unsafe input. Creation checks the commit and uses a create-only [update-ref transaction](https://git-scm.com/docs/git-update-ref). Deletion requires a matching direct ref and its exact expected object ID, including the tag object for annotated tags. The shared no-dereference transaction prepares, revalidates and publishes. Cancellation or a race can leave an unreachable annotated object. Inspect actual refs after uncertain publication. The desktop refreshes after a tag attempt.

The catalog handles direct commit tags and one level of annotated commit tags. Nested tags, non-commit targets, symbolic refs, arbitrary byte names and remote publication status are outside this view. Inspection reads at most 32 tag objects per selected commit and previews the first message line from a bounded annotation. No remote check, replacement or automatic publication occurs.

## Release targets

Release review checks the hosted lightweight tag and commit independently of local refs. Flux does not publish tags. See [race limitations](releases.md).
