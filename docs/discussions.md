# GitHub Discussions

Choose Discussions from a GitHub repository overview. The GitHub App needs effective Discussions read access for discovery, write for publishing, and the feature must be enabled for this repository. Category restrictions, locks and viewer permissions still apply. Verify those permissions with a disposable installation before release.

The worker uses fixed [GraphQL documents](https://docs.github.com/en/graphql/guides/using-the-graphql-api-for-discussions) and separate variables on GitHub.com. It checks the repository database ID and binds each topic to its node and number. GraphQL errors invalidate partial data. No provider documents run locally.

Browse 15 discussions per cursor page. Filter this page by title, author, number or category:name. Create using an existing category from the first 25, title and body. A recovered draft can show its stored category ID. Edits recheck viewer permission. Add top-level comments or reply to a root. Each page has up to ten roots with up to five replies each. Truncated threads are partial. Accepted answers are labeled. Mark or remove an answer when the returned viewer capabilities allow it.

Write checks use the first page. Targets outside that window may require GitHub. A successful post beyond the verification window can remain uncertain. Verify online before any further action. See [drafts and receipts](collaboration.md).

No category administration, polls, reaction mutations, comment editing, deletion, discussion conversion or full reply pagination. GraphQL schema and permissions still require live testing. [Native fixture](screenshots/collab-talk.png).
