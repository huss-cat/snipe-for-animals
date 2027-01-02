# Model training

Huss finds and names animals with one YOLO model, `crates/huss-bot/model/animals.onnx`. The suite in `tools/training` trains it with [Ultralytics YOLO](https://docs.ultralytics.com). Teach the model an animal when the game adds one, for example with a new zone.

## What you need

- [uv](https://docs.astral.sh/uv/). `tools/training/uv.lock` holds the exact version of every Python package.
- An NVIDIA graphics card. Training uses PyTorch with CUDA.
- `bun install`, which installs the Fredoka font that the game's rarity words are drawn with.
- Roblox, with its window wider than it is high.

## The suite

Each model is one description in `tools/training/models/<model>/__init__.py`: its start weights, input size, class names, training settings, where its scenes come from and how it is scored. The suite runs the same commands for every model:

```sh
uv run --project tools/training suite scenes <model> <data folder> <run folder> --val <real pictures> [--with <variants>]
uv run --project tools/training suite train <model> <run folder> [--seed N] [--epochs N]
uv run --project tools/training suite export <model> <run folder>
uv run --project tools/training suite score <model> <run folder>/<model>.onnx <pictures> [--against <other.onnx>]
uv run --project tools/training suite ship <model> <run folder>
```

The data folder is only read. Everything a run makes goes to its run folder, so give each run a new one. `run.json` in it says how the run was made: the commit, the package versions, the variants, the settings, the seed, hashes of the data and of the real pictures, and the scores. `train --resume` goes on from the last finished epoch after a stop. `export` takes `best.pt`, the epoch that did best on the real pictures, keeps the metadata of Ultralytics, adds the class names, and checks that the ONNX file answers like the PyTorch model. `score` names each picture where two models disagree. `ship` copies the ONNX file into `crates/huss-bot/model`.

`--with` changes one thing of the model for a run. `train` and `export` take it from `run.json`:

| Variant         | Changes                                                                                                                                        |
| --------------- | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| `yolo26`        | YOLO26 in place of YOLO11, same size                                                                                                           |
| `small`         | The size "small" in place of nano                                                                                                              |
| `augment`       | Ultralytics' own augmentation, mosaic too, but the colors stay as they are. Mosaic needs `rect` off, so training sees squares and takes longer |
| `input=992x512` | Another input size. It shows a window of `864 × 512 / 384` pixels, 1152 here                                                                   |

Join them with commas, such as `--with yolo26,input=992x512`. A new input size also needs `WIDTH`, `TALL`, `SCOPE` and `PISTOL` in `crates/huss-bot/src/scope/animals.rs` to match, before Huss or `score` can run the model.

`train` turns off Ultralytics' usage data, draws its plots, and keeps the confusion matrix and `train_batch0.jpg` in `train/`. Look at `train_batch0.jpg` before a long run. `run.json` gets the score of `best.pt` on the real pictures, for each animal too.

## Real pictures decide

`--val` names a folder of real pictures of the game, from recordings that nothing else uses. `best.pt` and every choice between runs come from it. Each recording in it is a folder with the square pictures of the scope that `soak` takes and a `labels.json` that gives every animal in each picture its box and name, in pixels of that picture:

```json
{
  "0010.png": [
    ["Chick", 310, 260, 352, 312],
    ["Cow", 480, 150, 512, 190]
  ]
}
```

Leave a picture out when it shows an animal that you can't name. A picture with an animal that has no box teaches the model that it is none. `samples` stays for comparing with older scores. Never train on it.

## Teach the model an animal

1. Add the animal to `crates/huss-notifier/src/animals.rs`, and its zone to `AREAS` in `crates/huss-notifier/src/game.rs`. A new rarity also needs its color in `COLORS` in `tools/training/models/animals/scenes.py`.
2. Copy `cutouts`, `backgrounds` and `things` of your data folder to a new one, such as `training/zone-20`.
3. Take pictures of every zone:

   ```sh
   cargo run --release -p huss-bot --example soak -- zones catches=0 pictures=60 out=target/watch
   ```

4. Cut the animals out of the pictures:

   ```sh
   uv run --project tools/training python tools/training/models/animals/cut.py target/watch/zones training/zone-20
   ```

   This writes every cutout to `training/zone-20/unsorted` and each zone without its animals to `training/zone-20/backgrounds`. The name of a cutout says where its feet were and how high the window was, such as `-y431-h1080`, so that `scenes` makes it as large as the animal is in the game at any window size. A name without `-h` counts as 864.

5. Move good cutouts of each animal from `unsorted` to a folder with the animal's name in `cutouts`.
6. Train in a new run folder, then score the model on real catches and ship it:

   ```sh
   uv run --project tools/training suite scenes animals training/zone-20 training/zone-20-run --val training/val-015
   uv run --project tools/training suite train animals training/zone-20-run
   uv run --project tools/training suite export animals training/zone-20-run
   uv run --project tools/training suite score animals training/zone-20-run/animals.onnx samples --against crates/huss-bot/model/animals.onnx
   uv run --project tools/training suite ship animals training/zone-20-run
   ```

   `scenes` puts the cutouts on empty zones, so that the box of every animal is known exactly, and 5% of them show a zone with no animal, only things that get taken for one. It adds the real pictures of `real` in the data folder to the training pictures. The class names are the folders in `cutouts`, and each has to be in `animals.rs`. Training takes about half an hour on an RTX 4090 and uses the whole card.

## Recordings of one kind of animal

When the range holds only one kind of animal, everything that moves is that animal, so its movement gives the box and the folder gives the name. Record each animal as `recordings/<animal>-<near|middle|far>/zones/<zone>/*.png`: square pictures of the scope, as high as the game window, one a second. Then unpack them into a new folder and add them to a data folder:

```sh
tar -xf round-1.zip -C training/round-1
uv run --project tools/training python -m models.animals.real training/round-1/recordings training/zone-20 3
```

The last number is how many animals were in the range. Only pictures in which that many moved, none at the crosshair, go to `real/<animal>-<view>/<zone>` with their boxes, and 10 cutouts of each recording go to `cutouts/<animal>`. A recording of an animal that isn't in `animals.rs` is skipped. Look at the `.jpg` of each recording in `real` before you train: it shows some of its pictures with their boxes.

## Name each cutout right

Compare each cutout with the animal's picture in the Animal Index before you move it, because a wrong name teaches the model wrong. Take a name only from the Index or from a catch, never from a guess.

Animals that hardly ever walk by can start with a cutout of their Index picture.

Cutouts of things that are no animal but get taken for one, like snowflakes, go to `training/things`. The model learns to give them no box.

## Keep your training folder

`training` holds the cutouts of every animal and stays out of git, so keep a copy of it. Never point a run folder at it.

Never train on the pictures in `samples`. They show how good the model is. [Development](development.md#measure-how-well-the-model-names-animals) shows how to collect them and measure the model.

## Train a model for an event

An event can need a model of its own, as the treasure room and the Goblin Mine did. The code and the models of both are in the tag `v0.7.1`. These lessons come from training them:

- **Take every class from several recordings**, also from the moment the bot needs it. The first chest model knew the chest from one recording, and missed it while the scope still faded in.
- **Label everything that shows, or leave the picture out.** A dragon without a label taught the next model to ignore it. Labels made by color or by an older model leave such gaps.
- **Hold out whole recordings, and check their labels by hand.** When you compare two models, look at the pictures where they disagree, not only at the totals.
- **Record at the lowest graphics**, which Huss sets itself. The crystals of the mine had other colors at the highest setting.
