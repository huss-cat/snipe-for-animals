# Releasing

Only the maintainers release Huss and deploy the server. Contributors need none of this.

## Keys

Releases need two keys in `.env.local` at the root of the repository. Git ignores that file.

```sh
HUSS_REPORT_KEY=<64 lowercase hex digits>
TAURI_SIGNING_PRIVATE_KEY=<path to the signing key file>
```

- **`HUSS_REPORT_KEY`** signs spawn reports, problem reports and the online connection. The server checks them with the same key, kept as its secret `REPORT_KEY`. A malformed key fails the build. Without the key, the apps neither watch for rare spawns nor send anything. The key ships inside every installer, so it only keeps out casual misuse.
- **`TAURI_SIGNING_PRIVATE_KEY`** signs the installers for the updater. Only `bun run release` uses it, and it asks for the key's password before it builds anything. Never write the password into `.env.local`: then whoever gets at your files has both.

Keep a backup of the signing key file away from your PC, keep its password in a password manager, and never commit either. An installed Huss accepts only updates signed with this key. If you lose the file or the password, make a new key, put its public key in both `tauri.conf.json` files, and tell everyone to install the next version by hand.

## Make a release

Check out the newest `main` with no local changes. For the first release in this repository, give the version:

```sh
bun run release 0.5.0
```

After that, say how much to raise the last version:

```sh
bun run release patch  # 0.5.0 to 0.5.1
bun run release minor  # 0.5.1 to 0.6.0
bun run release major  # 0.6.0 to 1.0.0
```

The release runs on your PC, not on GitHub. It waits until every check has passed on GitHub for that commit, builds and signs both installers at the new version, and puts `huss-setup.exe`, `huss-notifier-setup.exe`, `latest.json` and `notifier-latest.json` into a GitHub release. The version in the repository stays as it is. Nothing reaches players until you run this.

A release needs:

- A clean checkout of the newest `main`.
- Both keys in `.env.local`.
- `gh` signed in.
- A public repository that matches `repository` in the root `package.json`.

## Who can release

An installed copy accepts an update only when it is signed with the signing key for exactly the version it claims to be. Nobody without the key can update an installed copy, not even with access to GitHub or Cloudflare.

A first download has no such check. These settings protect it:

- Only people who may release have write access to the repository, and they sign in with two factors.
- **Release immutability** is on in the repository's settings, so nobody can swap a file of a published release.
- GitHub Actions has a read-only token and no secrets, so no workflow and no pull request can release.

## The server and the website

They are two Cloudflare Workers, and each deploys on its own:

- `apps/server` runs at `api.huss.cat`. It takes spawn reports and uploads. `/updates/latest.json` and `/updates/notifier-latest.json` answer with that file from the newest GitHub release.
- `apps/web` runs at `huss.cat`. Its download buttons lead straight to the newest GitHub release.

Merging never deploys them. Deploy by hand from a clean, up-to-date `main`, signed in to the Cloudflare account that has `huss.cat`:

```sh
bun run --cwd apps/server deploy
bun run --cwd apps/web deploy
```

The server needs four secrets: `DISCORD_WEBHOOK_URL` for spawn alerts, `DISCORD_ERRORS_WEBHOOK_URL` for problem reports, `DISCORD_LOGS_WEBHOOK_URL` for spawn pictures, and `REPORT_KEY`, which has the same value as `HUSS_REPORT_KEY`. For the first deploy, write them into a file outside the repository and pass it along. Cloudflare keeps them after that. The website needs no secrets.

```sh
bun run --cwd apps/server deploy --secrets-file <file>
```

Deploy the server before the first release, because the apps connect to it as soon as they start. The download buttons work once that release exists.

## Your own builds

A fork that ships its own signed builds must change two things in both `apps/overlay/src-tauri/tauri.conf.json` and `apps/notifier/src-tauri/tauri.conf.json`: the update address in `endpoints`, and `pubkey`. Otherwise its copies look for updates at `api.huss.cat` instead of at the fork.
