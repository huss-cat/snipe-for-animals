# Agent rules

Read [CONTRIBUTING.md](CONTRIBUTING.md) before you change anything. Its rules for code and for pull requests apply to you. Read [DESIGN.md](DESIGN.md) before you build or change UI. This file adds only how coding agents work here. The shared rules live in CONTRIBUTING.md, so that people and agents follow one copy.

## Flow

1. **Start:** run `git fetch`, then branch from the newest `main` of this repository. Never build on another branch, or on a local `main` you didn't just update.
2. **Build:** commit in small steps. For a bug, commit the failing test first.
3. **Test live** when the bot's behavior changes. See [Live tests](#live-tests).
4. **Finish:** delete your scratch files, test builds and recordings, also those in `target/`.

## Decide, don't ask

Look it up in the code, git, the pull request or the running program before you ask.

Ask only for:

- A merge, deploy or release that the person you work for hasn't asked for.
- Deleting something git can't bring back: commits that never merged, uncommitted changes, or recordings you didn't make.
- A game rule you can't see on the screen, or using up something the player owns.

Ask once, at the end, after all other work is done.

## Live tests

A live test takes over the mouse and keyboard of the PC. Run one only when all of these are true:

- Roblox is in the game.
- No Huss, soak run or other agent is using it.
- The mouse and keyboard have been idle for 30 seconds.

If the PC is busy, finish everything else first, then check again. If you don't work for the maintainer, run a live test only when the person you work for has said you may. Otherwise ask them to run it.

## Only for the maintainer's agents

You work for the maintainer when `gh repo view --json viewerPermission` says `ADMIN` or `MAINTAIN`. If it doesn't, skip this section: never merge, release or deploy, and never delete branches that aren't yours.

- Push and open the pull request as soon as the work has commits. Pushing, opening a pull request, live tests, updating from `main` and cleaning up merged work never need a question. Say what you did.
- Run the live test yourself once the PC is idle, as described above. Never hand it back as a task.
- Merge only when the maintainer says so, with `bun run land <pull request> [<pull request>…]`. It squash merges them in that order, deletes merged branches and their worktrees, then waits for the checks of `main`, which test them together. If those fail, tell the maintainer. It keeps and names whatever git can't bring back. Never merge with plain `gh`, because then nothing deletes the branch and its worktree.
- Release and deploy only when the maintainer asks. [Releasing](docs/releasing.md) has the steps.
