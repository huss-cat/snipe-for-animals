---
name: huss-fix
description: Find and fix the cause of a Huss problem report. Use when the user runs /huss-fix, or drops a Huss error report .zip or a video of a problem, with or without the error message.
argument-hint: "[report .zip or video] [error message or what the player said]"
---

# Fix a Huss problem report

Input: $ARGUMENTS

Take every report, video and player message in the input. If there is no file, ask for one and stop.

## 1. Read the report

```sh
bun apps/overlay/scripts/unpack-report.ts <file> [<file> ...]
```

It prints the versions, window size and settings, and writes `timeline.txt` and contact sheets of the frames. Times count back from the moment the report was saved. The full frames are in `frames/`.

1. Read the timeline and look at every contact sheet. Open single frames around the moment it went wrong.
2. `PLAYER` marks the player's own input. Check whether they caused the ending, or were getting out of an earlier problem.
3. The report's error is where Huss gave up. Go back to the first moment the screen and Huss's next step disagree.
4. Check whether it is already fixed: `git fetch --tags`, then `git log v<version in the report>..origin/main --oneline`. If it is, say which release has the fix and stop.

## 2. Prove the cause

- Run the real detectors on the report's frames with a throwaway test. Never name a cause from reading the code or from one picture.
- Compare with a report or fixture where it worked. Look at window size, display scale, chat and other panels on screen, language, and gun.
- Several reports from one player can share one cause.
- If the player's setup is the cause, such as chat covering the scope, tell the user what the player has to change. Don't build around it.
- If the report can't prove a cause, say what is missing and stop.

## 3. Fix it

1. Commit a failing test first, then the fix. Follow `CLAUDE.md`, above all: decide by what the screen shows, never by a fixed time.
2. Use a frame from the report as the fixture. Paint over chat, player names and avatars first.
3. Tests must never press real keys. `huss_input::tap` and `hold` do, also with `playing(.., true)`. Use `offline`, `Context::tap_key` or a pure function.
4. When a detector changes, run the old and the new one over all fixtures, the report's frames and `.audit` if it exists. Open every picture where they disagree.
5. Delete the throwaway test.

## 4. Test it live

The live test takes over the mouse and keyboard. Run it yourself, as the Flow in `CLAUDE.md` says.

```sh
cargo run --release -p huss-bot --example soak -- <feature> minutes=3 size=<width>x<height>
```

- `size` is the whole window. For the client size in the report, add 16 to the width and 39 to the height at 100% display scale.
- Add `zone=<choice>` to match the player's settings.
- Recreate what the player did, then run once at the normal window size.

## 5. Hand it over

Finish as the Flow in `CLAUDE.md` says. A release is `bun run release patch` from a clean `main`.

Reply with:

1. What went wrong, for each report, in plain words.
2. What was fixed and how it was tested. Say so if it was not tested live.
3. A short message the user can paste to the player.
