import type { FeatureSnapshot, TargetSnapshot } from "./model";

const zones =
  "Farm,Forest,Savanna,Jungle,Desert,Snow,Swamp,Ocean,Deep Sea,Dino,Circus,Spooky,Volcano,Sakura,Robot City,Kingdom,Myth,Alien Planet,Subzero".split(
    ",",
  );

const only = (id: string): TargetSnapshot => ({
  id,
  name: "",
  goal: "",
  choiceName: "",
  choices: [],
  choice: 0,
});

export const autoTrain: FeatureSnapshot = {
  id: "auto-train",
  name: "Auto x2",
  hotkey: "F6",
  state: "off",
  stats: null,
  status: "",
  ending: null,
  target: 0,
  targets: [only("auto-train")],
  hotkeyTaken: false,
};

export const targetsIn = (zone: number): readonly TargetSnapshot[] => [
  {
    id: "mystery-farm",
    name: "Mystery",
    goal: "Mystery animals",
    choiceName: "Zone",
    choices: [...zones, "Not in index"],
    choice: zone,
  },
  {
    id: "rarity-hunt",
    name: "Rarity",
    goal: "Animals in your deepest zone",
    choiceName: "Minimum rarity",
    choices:
      "Any,Uncommon+,Rare+,Epic+,Legendary+,Mythic+,Secret+,Ancient+,Divine+,Ethereal+,Cosmic+,Eternal+".split(
        ",",
      ),
    choice: 9,
  },
  {
    ...only("index-hunt"),
    name: "Missing",
    goal: "Animals missing from your index",
  },
];

export const autoCatch: FeatureSnapshot = {
  ...autoTrain,
  id: "auto-catch",
  name: "Auto catch",
  hotkey: "F7",
  targets: targetsIn(5),
};

export const animalFarm: FeatureSnapshot = {
  ...autoTrain,
  id: "animal-farm",
  name: "Animal farm",
  hotkey: "F8",
  targets: [only("animal-farm")],
};

export const chestFarm: FeatureSnapshot = {
  ...autoTrain,
  id: "chest-farm",
  name: "Chest farm",
  hotkey: "F5",
  targets: [only("chest-farm")],
};

export const mineFarm: FeatureSnapshot = {
  ...autoTrain,
  id: "mine-farm",
  name: "Mine farm",
  hotkey: "F4",
  targets: [
    {
      ...only("mine-farm"),
      goal: "Needs Low graphics",
      choiceName: "When finished",
      choices: ["Nothing", "Auto x2", "Auto catch", "Animal farm", "Chest farm"],
      choice: 3,
    },
  ],
};
