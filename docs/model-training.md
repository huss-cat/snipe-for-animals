# Model training

Huss finds and names animals with one YOLO model, `crates/huss-bot/model/animals.onnx`. The scripts in `tools/animals` train it with [Ultralytics YOLO](https://docs.ultralytics.com). Teach the model an animal when the game adds one, for example with a new zone.

## What you need

- [uv](https://docs.astral.sh/uv/). It installs the Python packages each script lists at its top.
- An NVIDIA graphics card. Training uses PyTorch with CUDA.
- `bun install`, which installs the Fredoka font that the game's rarity words are drawn with.
- Roblox, with its window wider than it is high.

## Teach the model an animal

1. Add the animal to `crates/huss-notifier/src/animals.rs`.
2. Take pictures of every zone:

   ```sh
   cargo run --release -p huss-bot --example soak -- zones catches=0 pictures=60 out=target/watch
   ```

3. Cut the animals out of the pictures:

   ```sh
   uv run tools/animals/cut.py target/watch/zones training
   ```

   This writes every cutout to `training/unsorted` and each zone without its animals to `training/backgrounds`.

4. Move good cutouts of each animal from `training/unsorted` to a folder with the animal's name in `training/cutouts`.
5. Train:

   ```sh
   uv run tools/animals/train.py training
   ```

   This puts the cutouts on empty zones, so that the box of every animal is known exactly, and writes `crates/huss-bot/model/animals.onnx` with the animals' names in it.

## Name each cutout right

Compare each cutout with the animal's picture in the Animal Index before you move it, because a wrong name teaches the model wrong. Take a name only from the Index or from a catch, never from a guess.

Animals that hardly ever walk by can start with a cutout of their Index picture.

Cutouts of things that are no animal but get taken for one, like snowflakes, go to `training/things`. The model learns to give them no box.

## Keep your training folder

`training` holds the cutouts of every animal and stays out of git, so keep a copy of it.

Never train on the pictures in `samples`. They show how good the model is. [Development](development.md#measure-how-well-the-model-names-animals) shows how to collect them and measure the model.

## Train a model for an event

An event can need a model of its own, as the treasure room and the Goblin Mine did. The code and the models of both are in the tag `v0.7.1`. These lessons come from training them:

- **Take every class from several recordings**, also from the moment the bot needs it. The first chest model knew the chest from one recording, and missed it while the scope still faded in.
- **Label everything that shows, or leave the picture out.** A dragon without a label taught the next model to ignore it. Labels made by color or by an older model leave such gaps.
- **Hold out whole recordings, and check their labels by hand.** When you compare two models, look at the pictures where they disagree, not only at the totals.
- **Record at the lowest graphics**, which Huss sets itself. The crystals of the mine had other colors at the highest setting.
