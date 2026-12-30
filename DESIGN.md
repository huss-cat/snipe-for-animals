# Design rules

This file records the current design language and changes with it. When a rule holds back a better design, change or remove the rule in the same PR.

## Layout

- **Overlay changes start from its current structure: one card with a header and settings gear, one row per feature with its hotkey and its live status on a second line, and one line about Huss as a whole below. Settings replaces that card in the same place. Improve within this structure first.**
  Why: three redesigns (per-feature cards, a hover-expanding pill, a two-pane panel) were tried and were less clear than the current card. Players already know where everything is in it.

- **A change of state never moves anything outside its own row. Rows have one height, the zone picture and key cap stay put, and every state (Waiting, a status, an error, the message of a feature that is done) uses the same line under the name. Only an error or such a message may grow its row, when it is too long for two lines.**
  Why: the card is watched while Roblox gains and loses focus all session, so a row that grew by 12 px made everything below it jump each time.
- **Feature rows sit on one raised surface with a hairline between them, and names stay bright when off. Colour and the status line show the state, not dimmed text.**
  Why: dimmed names on a bare panel looked flat and disabled when nothing was running.

## Colour and icons

- **The palette is neutral grey on near black, with the cat's orange as the one accent. Orange is only for the icon of what is running or picked, the dot on a feature that is on, a count that just went up, and focus outlines. Highlighted rows and tiles are grey, never tinted orange. Green, yellow and red are only for the watch dot, warnings and errors. Use the variables at the top of `apps/overlay/src/index.css`, never a raw colour in a rule.**
  Why: the overlay and the download page share one look, taken from T3 Code's dark theme.
- **The overlay's font is Cal Sans.**
- **Icons are Nucleo's filled 18 px set.**
  Why: over a busy game, outlines are too thin at this size and duotone fades into the card. They live in `apps/overlay/src/icons.tsx`. Ask a maintainer for a new one, because taking icons from the set needs a license.

## Interaction

- **Auto catch is one feature with a target. Click its row to pick the target. While it is off, the line under its name says what it will catch, such as "Mystery animals in Snow".**
  Why: only one feature runs at a time, and separate rows for Mystery farm, Rarity hunt and Index hunt were hard to tell apart.
- **What a feature needs for its next run is picked on its own row, not in Settings. Mine farm's row opens the list of what starts when the mine closes, and the line under its name says what was picked.**
  Why: players pick it anew for each visit, right before they press the hotkey.
- **Everything clickable changes on hover. Key caps are labels, not buttons, so they don't.**
  Why: without a hover state, players can't tell what they can click.

- **What changes moves once, in its own place: numbers roll, status text slides, a started row fades in, a pressed key dips and an error shakes once. Nothing moves while nothing changes.**
  Why: changes that snapped in one frame felt rough, but the card sits over the game all session, so constant movement would distract.

- **Settings are grouped by the feature they are for. Each group starts with its name and a hairline beside it. A setting that two features use gets a group that names both.**
  Why: in one long list, players couldn't tell which feature a setting changes.

- **In Settings, a setting with many options (such as the 19 zones) is one row showing the current value and a chevron. Its options open inline below the row on click and close when one is picked. Never show the full option grid by default.**
  Why: with every option list closed, Settings should fit its window without scrolling. An open list may scroll.

## Download page

- **The orange cat from the app icon sits still above the headline. Clicking it plays one of three "huss" sounds and shows "HUSS!". Nothing moves or makes sound on its own.**
  Why: the cat gives a barebones page its character. The live sniper scope and the dithered cat before it did too much.
- **Dark only. The cat's orange marks Download Macro and "HUSS!", and Discord's own blue marks its button. The page has one headline, a button per app with its version under the name, a full-width Discord Server button and the Windows versions. No feature list or helper text.**
  Why: the main goals are polish and cutting extra words.
