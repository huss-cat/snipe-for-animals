# Contributing to Huss for Snipe For Animals

Thank you for helping. This page tells you how to set up Huss, run it, check a change and open a pull request. The rules here are for everyone who changes the code, people and coding agents alike.

## What is welcome

- Fixes for bugs, each with a test that fails without the fix.
- Fixes after an update of Snipe For Animals breaks a feature.
- Fixes for window sizes, display scales or PCs where Huss fails.
- New animals for the animal model. See [Model training](docs/model-training.md).
- Clearer docs.

Before you build a new feature or change how a feature plays, ask in the [Huss Discord server](https://discord.gg/was5BQcfN9) or open an idea issue. This repository is only for Snipe For Animals. Macros for other games get their own repository in [huss-cat](https://github.com/huss-cat).

## Set up

You need Windows 10 or 11 and:

- The [Tauri prerequisites for Windows](https://v2.tauri.app/start/prerequisites/#windows): Microsoft C++ Build Tools with "Desktop development with C++", and WebView2.
- [Rust](https://rustup.rs). `rust-toolchain.toml` pins the version, and rustup installs it the first time you build.
- [Bun](https://bun.sh).
- [cargo-nextest](https://nexte.st), which runs the Rust tests: `cargo install cargo-nextest --locked`.
- Roblox and Snipe For Animals, to test a change in the game.

Then, in the repository:

```sh
bun install
```

`bun install` also turns on the pre-push hook in `.githooks`.

You need no keys. A copy built without `HUSS_REPORT_KEY` builds and runs, but sends nothing and shows no rare spawn alerts. A copy you build yourself never updates itself, because only a release is signed. [Releasing](docs/releasing.md) explains both keys.

## Run

Every app has the same three commands. At the root they cover all the apps. In a folder under `apps` they cover only that app.

```sh
bun run dev    # run from source and reload on changes
bun run build  # make the installers
bun run start  # build for release, then run it here
```

`bun run build` writes `huss-setup.exe` and `huss-notifier-setup.exe` to `target/release/bundle/nsis/`.

Only one copy of Huss can run, so `dev` and `start` first close the one that is open, such as your installed Huss. Open it again yourself afterwards. The same goes for Huss Notifier. Neither command makes a copy that updates itself.

The overlay finds the window titled `Roblox` by itself. Features run only in Snipe For Animals and while Roblox has focus.

To work on the card without Roblox, run its page in a browser with made-up data:

```sh
bun run --cwd apps/overlay dev:ui
```

Then open `http://localhost:1420/?data=farm`. The buttons at the bottom switch between the states in `apps/overlay/src/fixtures.ts`.

With `dev`, the website runs at `http://localhost:5173` and the server at `http://localhost:5174`. With `start`, they run at `http://localhost:4173` and `http://localhost:4174`. The server uses the placeholder secrets in `apps/server/.env.development`, so nothing reaches Discord. To use other secrets, put them in `apps/server/.env.development.local`, which git ignores. The website shows the version numbers from `api.huss.cat`, also when you run it yourself.

## Check

```sh
bun run check             # every check, side by side
bun run check typescript  # one part: typescript, server, web or rust
bun run check clippy      # one check by its name
bun run typecheck         # the TypeScript types
bun run fmt               # format TypeScript and Rust
```

`bun run check` runs the types, lint, format, tests, the UI build, clippy and the Rust tests, and shows them as a live list. Only a failed check prints its output. `scripts/check.ts` has the whole list. The pre-push hook runs only the quick ones, which take about a second. GitHub Actions runs every check on every pull request. It also checks the title, looks for known security holes and licenses that don't fit in the Rust packages with [cargo-deny](https://github.com/EmbarkStudios/cargo-deny), looks for known security holes in the JavaScript packages with `bun audit`, and checks the workflows with [zizmor](https://docs.zizmor.sh).

## Rules for code

- **Take game rules from the maintainers, not from guesses about the frames.** Ask in Discord when you aren't sure how the game behaves. [Development](docs/development.md#facts-about-the-game) lists the facts that are known.
- **Read [DESIGN.md](DESIGN.md) before you build or change UI.**
- **The bot acts only on game state it read from the current frame**, never on where a timed input should have left it. Status text names what the bot saw, not the setting. For example, Mystery shoots only an animal that the model and the game's rarity word both place in the chosen zone.
- **No fixed time decides what the bot does**, because every PC and connection has a different speed. Wait for what the screen shows with `Context::wait_until`, `wait_for` or `next_grab`. A `_TIMEOUT` is only the point where the bot gives up. Clippy fails on `Signal::sleep`. A wait that measures or paces something has `#[expect]` with its reason on the line. Nothing catches a decision made with `elapsed()` or `std::thread::sleep`, so look for those yourself.
- **One method per action, shared by every feature.** Look for the method on `Context` before you write a second one, and improve the shared one. A catch is left with `Context::respawn` right after the hit and never waited out, because the animal is already caught. The steps of `respawn` are private, so a feature that builds its own respawn doesn't compile. Animal farm keeps its own loop, which never respawns between catches.
- **Code that needs a test goes in a crate under `crates/`**, never in `apps/*/src-tauri`. The tests skip the app crates because Tauri is slow to build, and the pre-push hook fails on a test there.
- **Never skip a test, add a retry or push with `--no-verify` to get past a failed check.** Find out why it failed.

## Rules for tests

A test has to earn its place. A red check must always mean broken code, and no test is better than one that proves nothing.

**Write a test only for one of these:**

- A bug that happened. The test fails without the fix.
- Something a player would notice or can't undo: a used up Lucky Snipe, a click outside Roblox, lost settings, a broken update.
- A screen the bot reads, on a real picture of the game.
- Something two programs must agree on, such as the signature of a report or the fields the card reads.

**Before you keep it, break the code it guards and see it fail.** Say in the pull request what you broke. If it still passes, delete it.

**Never write a test that:**

- repeats a constant, a table or a formula from the code, or sets a value only to read it back.
- checks the steps inside the code instead of the result. It must still pass after a refactor that changes nothing for the player.
- checks what the compiler, the types or the linter already check.
- fails for the same break as another test. Add a row to that test instead.
- can pass without checking anything, such as an `assert!` inside an `if let`.

**Every test:**

- **gives the same result on a slow PC.** It never waits for real time to pass, compares how long something took, or counts what happened in a time. Hand the time in, or put old data in the storage. It may wait for something to happen. The limit for that is 60 seconds and only catches a hang.
- **leaves the PC alone.** It sends no real input, reaches no server but its own, and writes only to its own temporary folder.
- **takes less than a second.** If it can't, say why in the pull request. Load a model or read text at several sizes only when that is what the test is about.

**A test that fails without a bug gets fixed or deleted before anything else is merged.** A retry, a skip or a looser check only hides it.

**Delete a test when what it guards is gone or another test catches the same break.** Name that test in the pull request. Never delete one to turn a check green.

## Open a pull request

1. Branch from the newest `main`.
2. Commit in small steps. For a bug, commit the failing test first, then the fix.
3. If your change alters what the bot does in the game, test it live. [Development](docs/development.md#test-in-the-game) shows how. Say in the pull request what you tested, in which zone and at which window size.
4. Merge the newest `main` into your branch before you push.
5. Open the pull request and fill in the template.

The title of the pull request follows [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/): `type(scope): summary`, with `!` for a breaking change. For example: `fix(mystery): wait for the scope after a respawn`. Pull requests are squash merged, so the title becomes the one commit on `main`, and it must cover the whole change.

Screenshots and videos of the game help. Cover player names and chat before you post them.

Keep each pull request to one change. Don't reformat code you didn't change.

## Ask

- Questions: the [Huss Discord server](https://discord.gg/was5BQcfN9).
- Bugs and ideas: [issues](../../issues/new/choose).
- Security problems: see [SECURITY.md](SECURITY.md). Don't open a public issue.

By contributing, you agree that your contribution is licensed under the [GNU Affero General Public License 3.0](LICENSE) only, like the rest of Huss.
