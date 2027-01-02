# Development

This page explains how the code is laid out, how a feature is built, and the tools that test Huss in the game. [CONTRIBUTING.md](../CONTRIBUTING.md) covers setup, the commands and the rules.

## Layout

| Path                     | Contents                                                                            |
| ------------------------ | ----------------------------------------------------------------------------------- |
| `crates/huss-bot`        | The controller, the Roblox window, the features and their detectors                 |
| `crates/huss-input`      | Keyboard taps and holds, human-like mouse paths, relative moves                     |
| `crates/huss-notifier`   | Reads the rare spawn pop-ups and reports them                                       |
| `crates/huss-fixtures`   | Roblox frames that the tests run the detectors on                                   |
| `apps/overlay/src`       | The card (React, Tailwind, Vite)                                                    |
| `apps/overlay/src-tauri` | The Huss app: window placement, snapshots to the card, updates                      |
| `apps/notifier`          | Huss Notifier: the tray app around `crates/huss-notifier`                           |
| `apps/server`            | The server at `api.huss.cat`: spawn reports, uploads and updates (Hono)             |
| `apps/web`               | The website at `huss.cat` (TanStack Start)                                          |
| `scripts`                | The scripts behind the root commands, such as `release` and `land`                  |
| `tools/animals`          | Python scripts that train the animal model. See [Model training](model-training.md) |

The animal model is `crates/huss-bot/model/animals.onnx`. Mine farm isn't finished, and [Mine farm](mine-farm.md) holds everything known about it.

## How Huss sees the game

Huss captures the Roblox window and finds the game's buttons and text by what they look like, never by fixed positions. Every detector must work at every window size from about 900 to 3,600 pixels wide. `huss_fixtures::at_sizes` loads a frame at 0.7, 1 and 1.4 times its size, so that a test covers more than one size.

Huss reads text with the text recognition built into Windows, and it finds animals with the animal model. Only the model recognizes animals. Don't add a second way next to it.

## Add a feature

1. Add a module under `crates/huss-bot/src/features/` that exports a `Feature`, or a `Target` for Auto catch.
2. List it in `ALL` in `crates/huss-bot/src/features/mod.rs`.
3. Build it from the actions in `crates/huss-bot/src/actions/`. They are methods on `Context`, such as `respawn`, `enter_range`, `zoom_to_area`, `equip_when_due` and `reconnect`. Each one waits for what it sees on the screen.

If an action you need is missing, add it to `Context` so that every feature can use it. If an action falls short, improve the shared one instead of writing a second one.

## Test detectors with frames

Tests run the detectors on real frames in `crates/huss-fixtures/fixtures`. To add a frame, run the capture tool, then press F7 in the game to save the Roblox window as a PNG:

```sh
cargo run --release -p huss-bot --example capture -- target/frames
```

Cover player names and chat before you add a frame to the repository.

## Test in the game

Run a live test when your change alters what the bot does in the game. Open Roblox, leave the mouse alone and run:

```sh
cargo run --release -p huss-bot --example soak -- mystery-farm minutes=60
```

The soak tool times every round, stops when you touch the mouse or keyboard, and saves the last 40 seconds of frames around each problem to `target/soak`. It also records the whole run as a video there, about 0.6 GB an hour in a 1271x786 window. Its name is the time in the log at which it starts, in milliseconds. A file named `stop` in that folder ends the run. Instead of a feature, `zones` shoots in every zone and checks that each animal belongs there. Run the tool without arguments to see every option.

## Measure how well the model names animals

To collect named pictures of animals and measure how well Huss tells them apart:

```sh
cargo run --release -p huss-bot --example soak -- zones catches=10 samples=samples
cargo run --release -p huss-bot --example recognize -- samples
```

The first command shoots in every zone and keeps what the scope showed at the shot, in a folder named after the animal that was caught. While it does, it takes any animal, also those of other zones. It still only goes for what the model sees. It leaves out Mysteries, names it couldn't read, catches that took more than one shot, and names that don't fit the rarity over the animal. An animal of the same rarity right behind another can still take the hit, so look through the folders and delete pictures of a different animal.

The second command names the animal in every picture and counts the right, wrong and unsure answers. **Strays seen** are animals of another zone that it recognized as such, and **own refused** are animals of the zone that it took for strays. The pictures stay out of git.

## Measure how fast the model runs

```sh
cargo run --release -p huss-bot --example bench -- "samples/Bear/<picture>.png"
```

It times each step of a look, on the graphics card and on the processor, at three window heights. Leave the PC alone while it runs, and compare only numbers from the same PC and the same picture.

## Read a problem report

Problem reports reach the maintainers in Discord as `.zip` files. To unpack one into pictures and a timeline:

```sh
bun apps/overlay/scripts/unpack-report.ts <report.zip>
```

It needs `ffmpeg` on the path.

## Facts about the game

These rules come from the maintainers, who checked them in the game. Take new game rules from them too, not from guesses about the frames.

- The pen is always full, with 18 animals.
- Clicking skips the catch animation only while "CLICK TO SKIP" shows. The first catch of a variant never shows it and can't be skipped.
- Clicking anywhere closes the "CLICK TO CONTINUE" screen.
