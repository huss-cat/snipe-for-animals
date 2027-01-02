# Privacy

This page lists everything Huss and Huss Notifier send, when they send it, and who gets it. Anything not listed here stays on your PC.

Huss sends nothing about your Roblox account. No report carries an account name, an ID or a Roblox name, but pictures of the game can show player names and chat.

## Who gets the data

- **The Huss server** at `api.huss.cat`. It is a Cloudflare Worker that the Huss developers run. Its code is in [`apps/server`](apps/server).
- **Discord.** The server passes spawn alerts, spawn pictures and problem reports on to Discord. Spawn alerts go to the Huss Discord server. Spawn pictures and problem reports go to channels that the Huss developers read.
- **Cloudflare** carries every request to the server, from your IP address, and handles it as it handles any request.
- **GitHub** hosts the update files and installers.
- **Roblox** answers with the list of public servers when Huss opens the game again.

## What stays on your PC

- Huss sees the game through screen capture of the Roblox window only, never your desktop or other windows. It reads the game's text with the text recognition built into Windows, and it finds animals with an animal model that runs on your PC. Neither one sends anything.
- Your settings, in `%APPDATA%\com.huss.overlay\settings.json`.
- Huss reads your keyboard and mouse to know when you use them. It sends them only inside a problem report, as described below.

## Copies that send nothing

The installers from [huss.cat](https://huss.cat) and the GitHub releases are built with the report key. A copy built without it, such as one you build from this repository, doesn't watch for rare spawns, doesn't report them, doesn't open the connection that counts who is online, and doesn't send problem reports. It still asks Roblox for the [public servers](#public-servers). A copy of Huss run with `bun run dev` sends no problem reports either.

## Rare spawn reports

**Who sends them:** Huss and Huss Notifier.

**When:** while the app runs and a Roblox window is open, it watches the top of the window for the pop-ups that announce an Ascended or Infinite spawn. It does this whether or not Roblox has focus and whether or not a feature runs.

**What:** for each pop-up, the app sends the rarity, the animal and the zone to `https://api.huss.cat/spawns`:

```json
{ "rarity": "Ascended", "animal": "Ice Shark", "zone": "Subzero" }
```

The request carries a time and a signature made with the report key. The key ships inside every installer, so anyone can take it out. The signature only keeps out casual misuse. It doesn't prove that a report came from Huss.

The app gives up on a report 15 seconds after it read the pop-up, because an older alert is no use. The server posts each spawn to the Huss Discord server once, however many people report it.

**The picture:** if your report is the first one for that spawn, the app also sends a picture of the top part of the Roblox window, where it read the pop-up, so that a false alert can be checked. The picture goes to `https://api.huss.cat/uploads/spawns` with the spawn and the app's version. Chat and player names in that part of the window are in the picture.

## The online count

**Who sends it:** Huss and Huss Notifier.

**When:** all the time while the app runs, whether or not Roblox is open.

**What:** the app keeps one connection open to `wss://api.huss.cat/online`, so that the server can count how many copies of Huss and Huss Notifier are open. Someone who runs both counts twice. The app opens the connection with the same time and signature as a spawn report. After that it sends only a WebSocket ping every 30 seconds to keep the connection alive, and the text `ping` every 5 minutes to show that it is still there. The server answers with the number of connections open. The connection carries no ID, account or Roblox name.

## Problem reports

**Who sends them:** Huss only. Huss Notifier sends none.

**When:** when a feature stops with an error, or when Huss crashes.

**What:** one `.zip` file under 10 MB, sent to `https://api.huss.cat/uploads/errors`. It holds:

- Up to the last 10 seconds of what Huss saw in the Roblox window, including any chat and player names on screen. A crash report has no pictures.
- The last 60 seconds of:
  - What the card said.
  - The bot's own input, with the line of code that sent it.
  - The rare spawn pop-ups Huss read, and how each report ended.
  - Which device started running the animal model.
  - Your mouse and keys while Roblox was in front. Of your keys, it holds only the ones the bot also uses: W, A, S, E, Q, R, Shift, Enter, Esc, F10 and F11.
- The Huss and Windows versions, the display scale, the size of the Roblox window, the text recognition languages installed, whether the graphics card or the processor runs the animal model and the error when the graphics card couldn't, whether Huss and Roblox run as administrator, and your Huss settings.

Huss keeps an error report in `%APPDATA%\com.huss.overlay\outbox` until the server has taken it or turned it down, and then deletes it. While the server can't be reached, Huss tries again every 5 minutes.

A copy that sends no problem reports saves one in `%APPDATA%\com.huss.overlay\reports` instead. It saves one when a feature stops with an error, when you turn a feature off, and when the bot respawns to try again. It keeps the newest 5.

## Update checks

**Who sends them:** Huss and Huss Notifier, as installed from the official installers.

**When:** when the app starts, and every hour after that.

**What:** Huss asks `https://api.huss.cat/updates/latest.json` for the newest version, and Huss Notifier asks `https://api.huss.cat/updates/notifier-latest.json`. The server answers with the file from the newest GitHub release. When there is a newer version, the app downloads it from GitHub and checks its signature before it installs it. A request for an update carries nothing about you or your game.

## Public servers

**Who sends it:** Huss only.

**When:** when Huss opens the game again, after a crash, a lost connection or **Rejoin every**.

**What:** Huss asks `https://games.roblox.com` for the public servers of Snipe For Animals, to join one with few players. The request carries no account, cookie or Roblox name. Roblox sees your IP address, as it does when you play. Huss keeps the list and the last 10 servers it picked in memory only.

## Your IP address

Every request to the Huss server comes from your IP address. The Huss server uses the address only to limit how much one network can send. For that it keeps a keyed hash of the address, never the address itself. It keeps the hash for at most an hour, or for as long as the online connection stays open. For IPv6, the network is the first half of the address (its /64). The server code doesn't log the address.

## What the server keeps

- For each spawn it posts: the rarity, the animal, the zone and the time, for about an hour, so that it doesn't post the same spawn twice.
- For each open connection: when it was opened and when it last sent a ping, until it closes.
- The keyed hashes described under [Your IP address](#your-ip-address).

Spawn pictures and problem reports are not kept on the server. It passes them on to Discord, which keeps them in the channels that the Huss developers read.
