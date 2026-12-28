# Security

## Report a vulnerability

Report a vulnerability privately through GitHub: open the [Security tab](../../security) of this repository and click **Report a vulnerability**. Only the maintainers see the report. Don't open a public issue, and don't post it in Discord.

Say what an attacker can do, and how. Steps or a small proof help most.

## In scope

- The Huss and Huss Notifier apps, their installers and their updates.
- The server at `api.huss.cat`, whose code is in `apps/server`, and the website at `huss.cat`, whose code is in `apps/web`.
- The release and build scripts in this repository.

Examples: a way to run code on a player's PC through Huss, an update that installs without a valid signature, a way to read data that another player sent, or a way to post to Discord through the server other than as a spawn alert or report.

## Known and out of scope

- **The report key can be taken out of an installer.** Every public installer contains `HUSS_REPORT_KEY`, because the apps sign their reports with it. So the signature only keeps out casual misuse. Anyone can send made-up spawn reports with the key. The server limits how much one network can send.
- Bugs in Roblox, in Snipe For Animals, in Discord or in Cloudflare. Report those to their makers.
- A Roblox or game account punished for using Huss. See the README.
