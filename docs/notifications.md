# Notifications and local activity

## Credential audit

GitHub's [Notifications endpoints](https://docs.github.com/en/rest/activity/notifications) explicitly exclude GitHub App user access tokens, installation tokens and fine-grained personal access tokens for inbox and thread operations. Flux uses only the first type. Classic PATs and OAuth app tokens can support notifications with appropriate scopes but Flux accepts neither. [Repository watching](https://docs.github.com/en/rest/activity/watching) is a separate capability and is not implemented here.

GitHub Notifications ↗ opens the fixed github.com/notifications page in your system browser. Confirm the browser account there. Flux transfers no token, repository context or unread state. It performs zero notification API calls, polling, conditional refreshes or subscription changes. There is no native inbox, read/done/mute operation, badge or rate-limit budget for notifications. Recheck each endpoint before changing this policy.

## Offline activity

Local activity lists recently inspected issue and discussion details on this device. It has no delivery, read or subscription semantics. Open it via Accounts → Links for a saved association without resolving credentials. Offline data can predate edits, deletion or loss of access. Clear cached topics removes the local topic list and preserves the saved draft. Clear sensitive material before removing the account. Refresh a topic explicitly online. See [retention](collaboration.md) and [native fixture](screenshots/collab-offline.png).
