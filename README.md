# Huss for Snipe For Animals

Huss is a macro that plays the Roblox game [Snipe For Animals](https://www.roblox.com/games/134649509355224) (SFA) for you. It clicks the x2 training popups, snipes Mystery animals, hunts rare animals, and finds the animals your Animal Index is missing. It runs on Windows 10 and 11.

<img src="docs/images/overlay.png" width="420" alt="The Huss card: Auto x2 waiting on F6, Auto catch sniping in Snow on F7, Animal farm on F8, 2 Mysteries in 41 snipes, 1h 12m run time, watching for rare spawns, 128 online">

Huss is free and open source. It is not made by Roblox or by the makers of Snipe For Animals. Huss macros for other games will be at [github.com/huss-cat](https://github.com/huss-cat).

## Get started

1. Download Huss from [huss.cat](https://huss.cat). The [newest release](../../releases/latest) has the same files.
2. Run `huss-setup.exe`. Windows may say that it protected your PC, because it doesn't know the installer yet. Click **More info**, then **Run anyway**.
3. Open Huss. A small card shows up in the top-right corner of your main screen.
4. Open Snipe For Animals in Roblox.
5. Click the game so that it is in front, then press **F7**. Huss starts catching Mystery animals in the Farm zone.
6. Press **F7** again to stop. To catch something else, click the Auto catch row on the card.

Huss updates itself. You never need to download it again.

## What you need

- Windows 10 or 11.
- The English language pack. Add it in Windows Settings, under Time & language. Huss reads the game's text with the text recognition built into Windows, and it needs English for that.
- Roblox in a window from about 900 to 3,600 pixels wide. If the game is in full screen, Huss presses F11 and makes it a 1328 × 885 window.
- Roblox at the lowest graphics. Huss sets that itself every time a feature starts, with Shift+F10, and leaves it there. This needs Graphics Mode on Manual. To get your graphics back, set Graphics Quality in Roblox's settings.
- Roblox in front. Huss works only while the game window has focus, so leave the PC alone while it plays.

## Features and keys

Press a feature's key to turn it on. Press it again to turn it off.

| Key | Feature     | What it does                                           |
| --- | ----------- | ------------------------------------------------------ |
| F6  | Auto x2     | Clicks the x2 popup every time it shows up.            |
| F7  | Auto catch  | Catches the animals you pick, again and again.         |
| F8  | Animal farm | Catches the nearest animals in Farm as fast as it can. |
| F5  | Chest farm  | Opens treasure chests and brings home the best egg.    |
| F4  | Mine farm   | Melts crystals in the Goblin Mine and presses them.    |

Only one feature plays at a time. If you turn on more than one, the lowest one in the table plays and the others wait. While Chest farm waits for a chest, the next one that is on plays.

Click the Auto catch row on the card to pick what it catches:

- **Mystery** catches Mystery animals in the zone you pick. Pick **Not in index** to go through the Mysteries your index is still missing.
- **Rarity** catches animals in your deepest zone, from the **Minimum rarity** you pick and up, the rarest first.
- **Missing** finds the first zone your Animal Index hasn't finished, catches what is missing there, and claims the reward.

Animal farm needs a plot where walking backward leads straight into the range. Equip the first pistol before you start it.

While you are in the range, the game holds your mouse. Press **E** to leave the range before you click the card.

## Settings

Click the gear on the card to open settings.

- **Zone** and **Minimum rarity** pick what Auto catch goes for.
- **Go for rare spawns** makes Auto catch go after an Ascended or Infinite animal when the game announces one.
- **Lucky Snipe on Ascended** and **Lucky Snipe on Infinite** use a Lucky Snipe on those announced animals.
- **Equip best every** presses EQUIP BEST after that many catches.
- **Rejoin every** opens the game again after that many hours, because Roblox gets slow when it runs for a long time.
- **Overlay size** makes the card smaller or larger.
- Click a key to change it. Settings warns you when Roblox, another app or another feature uses the same key.
- **Discord server** opens the Huss Discord server.

**Go for rare spawns**, both Lucky Snipe settings, **Equip best every** and **Rejoin every** are off until you turn them on. [Features in detail](docs/features.md) explains each feature and setting, and what Huss does when Roblox crashes.

## Rare spawn alerts and Huss Notifier

Huss watches the game for the pop-ups that announce an Ascended or Infinite spawn. It reports each one, and the Huss Discord server posts one alert per spawn. Huss never clicks or types for this.

Huss Notifier is a small app for people who only want these alerts. It sits in the tray, watches for the same pop-ups and reports them. It never clicks or types, and it has none of the features above. Get it from [huss.cat](https://huss.cat) too.

[Privacy](PRIVACY.md) lists exactly what both apps send, and when.

## Is it safe to use?

Huss sees the game only through screen capture, and it plays with mouse and keyboard input, like a person. It doesn't change Roblox or its files.

A macro can still break the rules of a game or of Roblox. Use Huss at your own risk.

## Help

- Ask in the [Huss Discord server](https://discord.gg/was5BQcfN9).
- When a feature stops with an error, Huss sends a report to the developers by itself. You don't need to send anything.
- To tell us about a bug or an idea, [open an issue](../../issues/new/choose).

## For developers

Huss is written in Rust and TypeScript, with Tauri for the apps and a Cloudflare Worker for the server.

- [Contributing](CONTRIBUTING.md): set up, run and check your change, and open a pull request.
- [Development](docs/development.md): how the code is laid out and how to add a feature.
- [Releasing](docs/releasing.md): keys, releases and the server.
- [Model training](docs/model-training.md): teach the animal model a new animal.
- [Security](SECURITY.md): report a vulnerability.

## License

Huss is licensed under the [GNU Affero General Public License 3.0](LICENSE) only. The animal model is trained with Ultralytics YOLO, which uses the same license.

These parts have their own terms:

- The 14 icons in `apps/overlay/src/icons.tsx` are Nucleo icons under the [Nucleo license](https://nucleoapp.com/license).
- The table of the Goblin Mine and parts of the walker in `crates/huss-bot/src/features/mine_farm` come from the [Snipe For Animals Macro](https://github.com/jackappleteam/snipe-for-animals-macro) by Jackappleteam. They are under the GNU General Public License 3.0, in [LICENSE](crates/huss-bot/src/features/mine_farm/LICENSE) beside them.
- The Fredoka One font in `crates/huss-notifier/src/spawns` is under the SIL Open Font License, in [OFL.txt](crates/huss-notifier/src/spawns/OFL.txt) beside it.
- The Cal Sans and Fredoka fonts, installed from npm, are under the SIL Open Font License.

Roblox and Snipe For Animals belong to their owners. So do the game pictures in this repository.
