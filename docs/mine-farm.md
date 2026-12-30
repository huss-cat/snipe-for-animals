# Mine farm: what we know and what is left

Mine farm is a feature that farms the Goblin Mine by itself: melt crystals until the tank is full, press it into coins, and go on until the mine closes. It isn't finished. This page is for whoever goes on with it.

**The event ends on January 2, 2027 at 14:00 CET.** Delete this page when the feature is released or dropped.

## Where it stands

- **It plays the mine by itself** and is on the card. It has run in the game at Low graphics.
- **It is for Low graphics only.** The maintainer decided that on December 30, 2026, because Low is the most reliable for us. Huss sets it at every start. In windows under about 900 pixels high, Roblox's messages about it cover the tank for some seconds, so Mine farm waits up to 10 s for the tank.
- **The maintainer's bar for a release**, for a whole visit in the game: under 120 s for a tank on average, and never more than 3 s in one place without melting.

Live on December 30, 2026, 11 tanks in five rounds of 4 to 7 minutes:

| Window (inside) | First tank | Later tanks  | Longest time in one place without melting |
| --------------- | ---------- | ------------ | ----------------------------------------- |
| 916 × 616       | 112 s      | 129 s        | 0.9 s                                     |
| 1038 × 775      | 119 s      | 126 s        | 0.8 s                                     |
| 1326 × 853      | 104 s      | 126 s        | 0.8 s                                     |
| 1920 × 1009     | 106 s      | 136 s, 103 s | 0.9 s                                     |
| 2558 × 1360     | 113 s      | 118 s        | 1.1 s                                     |
| **Average**     | **111 s**  | **123 s**    |                                           |

- **Standing still: under 3 s in the game.** Only at the press it stands for 4 to 5 s, because of the scene. In the simulated mine, a few of the 24 visits had one longer stop, up to 4.6 s.
- **Time for a tank: 118 s on average over all 11 tanks, but not proven for a whole visit.** The later tanks take 123 s on average, and a whole visit is mostly later tanks. In the simulated mine, 24 visits of 9 minutes take 123 s too. Before the fixes of December 30 it was 132 s in the game.

## What is in the code

| File                                   | What it does                                                                                     |
| -------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `crates/huss-bot/model/coin-farm.onnx` | The YOLO model. It finds crystals, the round lights on the floor, and the press                  |
| `features/mine_farm/map.rs`            | The table of the mine: walls, lights, crystals, what stops the flame, and ways through it        |
| `features/mine_farm/place.rs`          | How a place in the picture and a place in the table belong together                              |
| `features/mine_farm/tracker.rs`        | Where the character is, from the crystals, the lights and the press in the picture               |
| `features/mine_farm/eye.rs`            | Runs the model on a frame                                                                        |
| `features/mine_farm/lamp.rs`           | Finds the lights by their color, because the model misses some of them in the dark               |
| `features/mine_farm/screen.rs`         | Reads the tank, the "COLLECT" prompt and the countdown, and tells the mine from the tunnel       |
| `features/mine_farm/mod.rs`            | The loop: look, decide, press the keys                                                           |
| `features/mine_farm/miner.rs`          | What to melt, where to walk and when to press. `Miner::next` takes a `Look` and returns an `Act` |
| `features/mine_farm/low-graphics.txt`  | What the model saw in two recordings at Low, as numbers, so that you can test without the videos |
| `features/mine_farm/firework.txt`      | The same for the start of a live test in which a firework hid what shows the way                 |
| `actions/walk.rs`                      | Finding a way and feeling walls, shared with Chest farm                                          |

To play the simulated mine and print every visit:

```sh
VISITS=16 MINUTES=45 cargo test --release -p huss-bot --lib never_gets_lost -- --nocapture
```

The table and the ideas behind the route come from the [Snipe For Animals Macro](https://github.com/jackappleteam/snipe-for-animals-macro) by Jackappleteam, at commit `acd4e41`. They stay under the GPL-3.0, whose text is in `features/mine_farm/LICENSE`.

## What is left

1. **An icon for the card.** It shows the bolt until a maintainer adds one.
2. **A better model** for the crystals it misses. See the next part.
3. **A live test of a whole visit**, in windows over 2,560 pixels wide, and on other PCs.

## What costs the time

- **The press costs about 20 s of every tank:** about 14 s to walk there and 6 s for its scene. Ending a tank near the press is already in the plan.
- **How fast the crystals come back is the limit.** Always knowing which ones are back would save only 4 s a tank in the simulated mine, and a planner that compares many routes 8 crystals ahead was no faster than going round.
- **The model misses four crystals** in a third to nearly all of the looks: numbers 5, 19, 20 and 25, most of them pale in front of the green wall. It puts a box around them but scores it near zero, so they were probably not marked in its training pictures. Mirroring, more light or a lower cut-off don't help. Until there is a better model, `HARD_TO_SEE` names them, and Huss burns them where the table says they stand.
- **The way counts.** Going to the next best crystal takes 112 s a tank in a simulated mine without luck. Planning the whole way up to the press takes 103 s. Planning two tanks ahead was no better.
- **A busy computer.** When the picture came 0.2 s late, every turn looked like a wall, and Huss shook itself loose from nothing. Now it compares the picture with the keys it held 0.15 s before.
- **Pressing at 96% saves about 8 s a tank.** The press pays for every liter, and the last few took 10 to 25 s to find.

## Rules for the feature

- Press E only while "COLLECT" is on the screen. The exit of the mine works with E too.
- Never click near the left edge, where the Shop button is. If the shop opens anyway, close it.
- Never buy anything.
- Let go of every key and button as soon as the tank bar is gone.
- When neither the tank bar nor the tunnel shows, stop with "Walk into the Goblin Mine first".
- Only the model finds crystals. Don't add a check by color next to it. The lights are different: they are found by color too.
- The view is straight down, all the way out, and the camera doesn't turn. The model is trained for that view.
- Shift lock has to be off.

## Facts about the mine

"Seen" was measured in our recordings, "maintainer" comes from the maintainer, and "macro" comes from the other macro and wasn't checked by us.

**The visit**

- The rift opens every 30 minutes, 15 minutes after a chest. (seen)
- A visit lasts 45 minutes, then the game sends the player back to the plot. (maintainer)
- In the last minute, a red "ENDS IN 0:59" counts down at the top right. Then a scene of about 3 s plays. (seen)
- What is in the tank stays there for the next visit. (maintainer, and seen once with 2,200 liters)

**The tank and the press**

- The tank holds 3,000 liters. A crystal gives about 100, and a liter gives 10 coins. (seen)
- The press also takes a tank that isn't full: 2,877 liters gave 28,766 coins. (seen)
- The bar looks full from about 2,900 liters on. "TANK FULL! USE THE PRESS!" and the yellow arrows to the press only come at 3,000. (seen)
- "COLLECT" shows within about 4 tiles of the front of the press. (seen)
- Pressing plays a scene of about 6 s, and the view comes back by itself. The tank reads 0L only near the end. (seen)
- A player filled two tanks in 85 and 115 s. (seen)

**The crystals and the flame**

- Hold the left button with the pointer on a crystal. The flame goes to the pointer. The game doesn't notice a pointer that is only placed somewhere, it needs real mouse movement. (seen)
- A crystal in reach melts in 1.3 to 1.8 s. The tank rises 2.5 to 3.5 s after the start. (seen)
- The flame melts a crystal equally fast from up to 10.3 floor tiles, measured to the middle, and not at all from 10.6 on. (seen)
- A crystal in the flame gets smaller evenly, by about 40% of its size a second, and breaks at about 42%. When the flame leaves it earlier, it stays as it is. (seen)
- The smoke can hide it for a moment, so not seeing it doesn't mean that it is gone. (seen)
- Big round rocks, the small pointed rock, the lamp pillars and loaded carts stop the flame. Ice, low fences, barrels and crates don't. (seen)
- The outline around a crystal and the hand pointer also show on a crystal behind a rock, so they prove nothing. Only a shrinking crystal or a rising tank does. (maintainer)
- A third of the crystals are back after 60 s, half after 70 s, 89% after 90 s and nearly all after 100 s. (seen, 243 crystals)
- Crystals up on the steps often don't melt from below, probably because the edge of the step stops the flame. Three do: two beside the press, but only from the east, and one in the north. (seen, once each)
- The blue ice is no crystal.

**The view and the mine**

- The mine and its crystals were the same in all three visits we compared. (seen)
- In all our recordings the camera looked the same way: 351 degrees in the table. (seen)
- The camera stands about 15.3 tiles above the floor. The ceiling changes that by about 10% from place to place, so measure in floor tiles and never in pixels. (seen)
- The game draws the bar with the items and the shop button in pixels, and smaller in windows under about 1,280 pixels wide. The slot of the item in hand is 65 pixels wide in larger windows. The tank grows with the window. (seen from 916 to 2,558 pixels)
- Close to a wall below the character, the camera jumps right up to it and the picture is useless. Walk away from the wall and don't fire. Zooming in by 3 notches didn't help. (seen)
- The character walks about 5.8 tiles a second. (seen and macro)

| Where         | Tank bar on the right | Paw button on the right               |
| ------------- | --------------------- | ------------------------------------- |
| In the mine   | yes                   | no                                    |
| In the tunnel | no                    | yes                                   |
| On the plot   | no                    | yes, and the INDEX button on the left |

## How good the model is

Crystals counted by eye on 12 pictures for each setting that the model wasn't trained on:

| Graphics | Found          | Wrong |
| -------- | -------------- | ----- |
| Low      | 68 of about 72 | 0     |
| Half     | 37 of about 39 | 0     |
| Max      | 12 of 19       | 0     |

- At Low and half, nearly everything it misses is at the edge of the picture.
- At Low and half a crystal is pale yellow. At max it is orange with blue-grey, and we have only one recording of 11 minutes there, part of it stuck at a wall. That is why max is out.
- The test pictures come from the end of one recording for each setting, so they don't show the whole mine.
- It is a YOLO11 nano with turned boxes, trained from the plain starting weights. The videos and training scripts aren't in git, because they show a player's name. Ask the maintainer for them.

## How well it finds its place

- It follows up to 4,000 guesses of where it is and keeps the ones that fit what it sees. Each new guess explains something in the picture.
- Once it was sure of its place, new guesses can only be as far away as it can have walked since, and they keep the way the camera looks.
- Standing still shows the same picture again and again, so most of the proof comes from walking.
- The camera usually looks 8 degrees to the left of the table's up. In four live tests it was turned by 5 to 20 degrees more, so it turns the view back once when it is sure. After that it ignores anything under 20 degrees, because nobody turns the camera while it plays.
- When it isn't sure, and three times a second when it is, it compares what it sees with every place in the mine, whichever way the camera looks. If one place fits far better than all others, it is there. In four live tests that answer was right every time, about 650 looks. After a turn that it didn't know of, it found itself again within 1.5 s.
- Turning the view also moved the pointer up a bit, which tilted the camera from 10 to 25 degrees. Then nothing was where it should be, and it walked into the tunnel. Every turn now pushes the view back down.
- In five recordings of live tests it was right in 135 of 148 looks with 5 or more things in them.

## What the simulated mine leaves out

Its numbers are only as good as these guesses:

- The model finds about 92% of the crystals and 80% of the lights in every look.
- Everything stands up to 0.4 tiles beside its place in the table, in each direction.
- There are 14 hidden obstacles, and up to 2 crystals never melt.
- The game shows an input after about 0.13 s.
- The camera is pushed in when a wall is within 2.3 tiles below the character. Our recordings neither proved nor disproved that.

It has no goblins, no other players and no real steps.

## What was tried and didn't work

- **A script that goes to the nearest pale yellow spot**, without a map or a model. Its best full tank took 302 s. It got stuck at walls and fired at nothing. Use nothing of it.
- **A map stitched together from our own pictures.** It cost hours and still had seams. The table of the other macro was better.
- **Walking back when the flame stops working**, and standing right beside a wall for crystal 26. Neither made a tank faster in the simulated mine.
- **One fixed order for the round**, however short. In the simulated mine it was slower than planning with what is back.
- **Switching to the next crystal before the last one breaks.** How small they get before that differs too much.
- **Making the statues smaller on the map.** Then it fired into them.
- **Counting a crystal as failed as soon as it left the picture.** That blocked good crystals for a minute.
