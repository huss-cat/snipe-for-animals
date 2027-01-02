# Features in detail

This page explains how each part of Huss behaves. The [README](../README.md) has the short version.

## The card

The card sits in the top-right corner of your main monitor and stays on top of other windows. It shows each feature's key and what the feature is doing, what Huss has caught since it opened, how much that is per hour, and whether Huss is watching for rare spawns.

The number per hour is everything a feature has caught, divided by its run time. It shows after the first minute, because one early catch says little.

The card never takes focus. It takes clicks only on its buttons, the zone picker and the settings panel. Everywhere else, clicks go through to the game. In the range the game holds the mouse, so press E to leave the range before you click the card.

The Auto catch row and the gear are locked while a feature runs. Features pause while settings is open. An open list holds back only the feature it belongs to, and closes when another one starts.

Huss saves your choices to `%APPDATA%\com.huss.overlay\settings.json`.

## Keys

Each key turns its feature on or off. While several features are on, the lowest one in the table on the README plays and the others wait.

A key also works while you hold Shift, except in Roblox's own shortcuts, such as Shift+F5. Shift can also turn on Roblox's shift lock, and Equip best doesn't work with shift lock on.

In settings you can change any key, or use a shortcut such as Ctrl+M. Settings warns you when Roblox, another app or another feature also uses the key.

An update from 0.3.1 or older resets your keys once, because some of the old ones clashed with Roblox's shortcuts. The card and settings say so until you close settings.

## Graphics

Every time a feature starts, Huss presses Roblox's own shortcut Shift+F10 ten times, which sets the graphics to the lowest step. Roblox ignores the shortcut while Graphics Mode is on Automatic. Then the game looks the same for everyone who uses Huss, and problems are easier to find and fix. Huss doesn't set them back when you stop. Turn them up again under Graphics Quality in Roblox's settings.

## How Huss finds animals

Every hunt finds animals with an animal model. The model looks at the scope and says where each animal is and which one it is. Huss goes for the one it wants, follows it while it walks, and shoots only while the game's own rarity word over it fits. So Mystery leaves alone the animals that walked in from the zones beside yours.

The model runs on your PC with what Windows has built in, on the graphics card if it can and otherwise on the processor. It sends nothing. If Windows can't run it, the feature stops and says so.

## Auto catch

Click the Auto catch row to pick its target. While Auto catch is off, the line under its name says what it will catch, such as "Mystery animals in Snow".

### Mystery

Mystery walks into the range, zooms to the zone you pick, snipes an animal, and counts the Mystery catches. It respawns right after the hit instead of watching the reveal. You keep the animal.

With **Not in index**, Mystery reads the Mystery tab of your Animal Index and snipes in the first zone in your range whose Mystery you don't have yet. It reads the index again every 10 catches. When every Mystery in your range is in your index, it stops and names the zones beyond your range that still have one.

### Rarity

Rarity scans your deepest zone through the scope and shoots animals of the **Minimum rarity** you pick or rarer, the rarest first. It shoots only animals of that zone, also when an animal of the zone before walks in with a fitting rarity.

Rarity starts out picky. First it shoots only the two best rarities your deepest zone has. The longer it finds none, the more rarities it accepts, down to the minimum rarity you picked. Of animals of the same rarity, it prefers the one that earns the most.

### Missing

Missing finds the first unfinished zone in your Animal Index, hunts the animals missing there and claims the reward. It goes straight for the animals your index lacks. The ones that almost never show up get more time before it reads the index again.

## Animal farm

Animal farm catches the animals of the Farm zone as fast as it can. It finds them with the same animal model through the pistol, already in the first dark picture of the range, and goes for the largest one.

- It needs a plot where walking backward leads straight into the range.
- Equip the first pistol or the Bandit Six before you start it.
- It doesn't need shift lock. Without shift lock, leave the pointer over an empty part of the game, because Animal farm clicks wherever the pointer is.
- When a catch can't be skipped, it respawns instead of waiting. You keep the animal.
- It never looks whether a Lucky Snipe is on, so turn yours off before you start it. When Huss itself left one on, Animal farm doesn't start until Auto catch has turned it off.

## Chest farm

Chest farm waits on your plot until a treasure chest stands in the Farm zone. Then it walks into the range, shoots the chest, breaks as many piles of treasure as it can, stays out of the dragon's attacks, and hatches the egg. It finds the piles and the attacks with a model of its own.

- Start it outside the Goblin Mine. A respawn in there doesn't lead back to your plot.
- It can take turns with another feature. Turn on Animal farm as well, and it plays until the next chest is there. Huss reads that time from the countdown on your plot.
- Turn shift lock off. With it, every move of the mouse turns the view.
- A shot at the chest never uses a Lucky Snipe, so Chest farm leaves yours as it is.
- It leaves a pile when an attack comes, and goes back afterwards.
- It turns the view so that it looks down from above. Leave the camera alone during a round.
- Chests go away on January 2, 2027 at 14:00 CET. Chest farm then disappears from the card.

## Mine farm

**It works only at the lowest graphics.** Huss sets them itself, see [Graphics](#graphics), but only while Graphics Mode is on Manual. At higher settings the crystals look different, and Huss misses many of them.

Walk into the Goblin Mine yourself, then turn it on. It melts crystals until the tank is full, presses the tank into coins, and goes on until the mine closes. It never buys anything.

- Turn shift lock off, and leave the camera alone. It looks down from above and turns the view the way it needs it.
- If it walks out into the tunnel, it walks back in.
- Click the Mine farm row to pick what starts when the mine closes, for example Animal farm. With **Nothing**, Mine farm only turns itself off.
- Walk in again yourself when the next rift opens.
- The mine closes for good on January 2, 2027 at 14:00 CET.

## Settings

Settings has two tabs. **General** holds the settings below, and **Hotkeys** holds the key of each feature. You pick the zone and the minimum rarity on the Auto catch row of the card.

**Equip best every** opens My Animals after that many catches and presses EQUIP BEST. Turn shift lock off for it, because shift lock keeps the mouse off the buttons. It is off until you set it.

**Rejoin every** closes Roblox between two catches once the game has been open that many hours. Then it opens the game again and carries on, because Roblox can get slow when it stays open for long. It works in Auto catch, and it is off until you set it. You land on a public server, one with few players if Roblox lists any, so leave it off in a private server.

**Go for rare spawns** makes Auto catch go after an Ascended or Infinite animal when the game announces one. Between two catches, within 90 seconds of the pop-up, it zooms to the announced zone. It looks for a label of that rarity for up to a minute, again after a miss, and then carries on with what it was catching. It skips a zone your range doesn't reach. It is off until you set it, and it needs a copy of Huss that watches for rare spawns.

**Lucky Snipe on Ascended** and **Lucky Snipe on Infinite** show while Go for rare spawns is on. They use a Lucky Snipe on an announced animal of that rarity. Both are off until you set them, and no other rarity ever gets a Lucky Snipe. With none left, the game can offer to sell you one. So Huss presses Q only when the card at the right of the scope shows the Lucky Snipe off, with a digit in front of READY.

A Lucky Snipe stays on after the shot it was used for, and you can turn one on by accident. So when the scope shows one on, Auto catch turns it off before it shoots, also with these settings off. When Huss can't tell whether it is off, it goes on. But when Huss itself may have left one on, also before a crash or a restart, or when one of these settings is on, it shoots nothing and stops the feature.

**Size** makes the card small, medium or large.

**Discord server** opens the Huss Discord server in your browser.

## When Roblox crashes

If Roblox crashes or loses the connection while a feature is on, Huss opens the game again, waits until it has loaded, collects your offline earnings and carries on. If the game doesn't load, Huss closes it and tries again, up to 10 times, with longer waits in between. Huss leaves Roblox closed if you closed it yourself or if every feature is off.

## Virtual machines and Remote Desktop

Features run only in Snipe For Animals and while Roblox has focus. On Roblox's home page or in another game they wait, and the card says to open Snipe For Animals. In a virtual machine, leave Huss and Roblox running at the machine's console. A Remote Desktop session locks the screen when you disconnect, and the features stop.

## Rare spawn alerts

While Huss runs and a Roblox window is open, it watches the top of the window for the pop-ups that announce an Ascended or Infinite spawn. Only these two rarities are announced on every server at once. Huss watches whether or not Roblox has focus and whether or not a feature runs, and it never clicks or types for this. On Windows 10, Windows draws a yellow border around Roblox while Huss watches it.

Huss reports each pop-up to the server at `api.huss.cat`, which posts each spawn to Discord once, however many people report it. [Privacy](../PRIVACY.md) lists what a report holds.

## Huss Notifier

Huss Notifier only watches for rare spawns, for people who don't want the macro. It has no window, card, keys or web view. It never clicks or types, and none of Huss's macro code is in it. It sends the same reports as Huss.

It lives in the tray. Its tooltip and the first line of its menu say what it sees:

- "Watching Roblox"
- "Roblox isn't open"
- "Can't watch Roblox"
- "This build can't report spawns", in a copy built without the report key

While it knows the count, the tooltip and the next line of the menu say how many copies of Huss and Huss Notifier are open, such as "128 online". The last item of the menu is Quit.

## Updates

An installed Huss checks for a newer version when it starts and every hour after that. It downloads the update in the background and checks its signature. The card shows the download, then **Restart to update**, which installs the update at once while no feature is on.

Otherwise Huss installs the update by itself once all of these have been true for a minute: no feature is on, settings are closed, and the card shows no error and no message of a feature that is done. When nobody has used Huss since it started, it doesn't wait for that minute. The installer starts Huss again when it finishes. If an install fails, **Retry update** tries again.

Huss Notifier checks for a newer version when it starts and every hour after that, and installs one as soon as it has downloaded it. It never updates into full Huss.
