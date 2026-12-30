# Mine farm: what we know and what is left

Mine farm is a feature that farms the Goblin Mine by itself: melt crystals until the tank is full, press it into coins, and go on until the mine closes. It isn't finished. This page is for whoever goes on with it.

**The event ends on January 2, 2027 at 14:00 CET.** Delete this page when the feature is released or dropped.

## Where it stands

- **Nothing plays it yet.** The model and the walker exist, but no feature is in `ALL`, and nothing here has run in the game.
- **It is for Low graphics only.** The maintainer decided that on December 30, 2026, because Low is the most reliable for us.
- **It misses the bar for a release**, in a simulated mine:

|                                                  | Now                                            | Bar         |
| ------------------------------------------------ | ---------------------------------------------- | ----------- |
| Average time for a tank, 16 visits of 45 minutes | 139 s (129 to 156 s per visit)                 | under 120 s |
| Longest time in one place without melting        | 79 s, and only 1 of 16 visits stayed under 3 s | 3 s         |

The maintainer set that bar for a whole visit in the game.

## What is in the code

| File                                   | What it does                                                                                     |
| -------------------------------------- | ------------------------------------------------------------------------------------------------ |
| `crates/huss-bot/model/coin-farm.onnx` | The YOLO model. It finds crystals, the round lights on the floor, and the press                  |
| `features/mine_farm/map.rs`            | The table of the mine: walls, lights, crystals, what stops the flame, and ways through it        |
| `features/mine_farm/place.rs`          | Where the character is, from the crystals and lights in the picture                              |
| `features/mine_farm/miner.rs`          | What to melt, where to walk and when to press. `Miner::next` takes a `Look` and returns an `Act` |
| `features/mine_farm/low-graphics.txt`  | What the model saw in two recordings at Low, as numbers, so that you can test without the videos |
| `actions/walk.rs`                      | Finding a way and feeling walls, shared with Chest farm                                          |

The module is behind `#[cfg(test)]` in `features/mod.rs`, because nothing uses it yet.

To play the simulated mine and print every visit:

```sh
VISITS=16 MINUTES=45 cargo test --release -p huss-bot --lib never_gets_lost -- --nocapture
```

The table and the ideas behind the route come from the [Snipe For Animals Macro](https://github.com/jackappleteam/snipe-for-animals-macro) by Jackappleteam, at commit `acd4e41`. They stay under the GPL-3.0, whose text is in `features/mine_farm/LICENSE`.

## What is left

1. **Load the model.** Give the mine an `Eye` like the one in `chest_farm/room.rs`. The input is the same: 1024 × 640, cut from the middle of the window. The answer has 8 rows: 4 for the box, one each for `crystal`, `light` and `press`, and the angle. `Context` still has a slot made only for Chest farm's `Eye`. The maintainer wants one way that works for every feature, and a change that keeps the models loaded between runs is planned for the same place. Ask about it first.
2. **Read the screen:** how full the tank is, the "COLLECT" prompt, and whether the player is in the mine, in the tunnel or on the plot.
3. **Write the feature:** the start in the tunnel, `look_from_above`, the loop around `Miner::next`, the pointer, the press, and the end of the visit.
4. **Put it on the card:** one line in `ALL`, last, with F4 as its key. Set its `goal` to "Needs Low graphics", so that the card says so while it is off. It ends like Chest farm, with the same `EVENT_END`.
5. **Test it in the game** and compare it with the simulation. Then work on the speed.

## What costs the time

- **The press costs about 20 s of every tank:** about 14 s to walk there and 6 s for its scene. Ending a tank near the press is already in the plan.
- **It loses its place in corners** where it sees one thing or none. That is where it stands around, most often near (1.95, 1.7) in the table.
- **The route isn't the problem.** A fixed round, the plan of the other macro and looking 6 crystals ahead all took about the same time.
- **Wrong places in the table cost about 11 s a tank**, crystals that never melt about 12 s, and hidden obstacles about 5 s. Without any of them, a tank still took 124 s.

## Rules for the feature

- Press E only while "COLLECT" is on the screen. The exit of the mine works with E too.
- Never click near the left edge, where the Shop button is. If the shop opens anyway, close it.
- Never buy anything.
- Let go of every key and button as soon as the tank bar is gone.
- When neither the tank bar nor the tunnel shows, stop with "Walk into the Goblin Mine first".
- Only the model finds crystals. Don't add a check by color next to it.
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
- The flame reaches 11.7 to 12.0 floor tiles, from the character to the middle of the crystal. Huss uses 11. (seen)
- Big round rocks, the small pointed rock, the lamp pillars and loaded carts stop the flame. Ice, low fences, barrels and crates don't. (seen)
- The outline around a crystal and the hand pointer also show on a crystal behind a rock, so they prove nothing. Only a shrinking crystal or a rising tank does. (maintainer)
- Most crystals are back after 48 to 60 s, some only after 100. (macro) We saw 52, 72 and 93 s.
- Crystals up on the steps often didn't melt from below. The edge of the step probably stops the flame, but that isn't checked for each one.
- The blue ice is no crystal.

**The view and the mine**

- The mine and its crystals were the same in all three visits we compared. (seen)
- In all our recordings the camera looked the same way: 351 degrees in the table. (seen)
- The ceiling changes the camera's height by about 10% from place to place, so measure in floor tiles and never in pixels. (seen)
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

- The table was made for another camera view. It still fits what the model sees in ours, mostly within 0.7 tiles. We corrected it with our recordings.
- When it knows the way the camera looks, one picture was enough in 80% of the looks with 3 or more things. In recordings the table wasn't corrected with, it was 67%.
- At the start it doesn't know that way. One picture then often fits somewhere else too, so four guesses have to agree. At Low, 25 of 30 starts ended up right, usually after 2 to 5 s, and 5 ended up wrong.
- One wrong match used to turn and drag it further and further away. Now the direction is nearly locked, one thing alone moves it less, and after a loss it first looks close to where its steps took it.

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
- **Counting a crystal as failed as soon as it left the picture.** That blocked good crystals for a minute.
