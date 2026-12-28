import leven from "leven";
import { literal, object, type output, string } from "zod";
import { config } from "./huss.config";

type Rarity = keyof typeof config.discordRoles;

const PLAIN_NAME = /^[A-Za-z0-9][A-Za-z0-9 '.&-]*$/u;

function isRarity(name: string): name is Rarity {
  return Object.hasOwn(config.discordRoles, name);
}

const RARITIES = Object.keys(config.discordRoles).filter((name) => isRarity(name));

function canonicalRarity(reported: string) {
  return RARITIES.find((rarity) => rarity.toLowerCase() === reported.toLowerCase());
}

function collapseWhitespace(name: string) {
  return name.trim().replaceAll(/\s+/gu, " ");
}

const GlobalRarity = string().trim().transform(canonicalRarity).pipe(literal(RARITIES));

const PlainName = string()
  .transform(collapseWhitespace)
  .pipe(string().max(config.report.maxNameLength).regex(PLAIN_NAME));

export const SpawnReport = object({ rarity: GlobalRarity, animal: PlainName, zone: PlainName });

export type Spawn = output<typeof SpawnReport>;

function letters(name: string) {
  return name.toLowerCase().replaceAll(/[^a-z0-9]/gu, "");
}

function isSameName(seen: string, reported: string) {
  const seenLetters = letters(seen);
  const reportedLetters = letters(reported);
  const longest = Math.max(seenLetters.length, reportedLetters.length);
  const allowedMisreads = Math.floor(longest / config.sameSpawn.lettersPerMisread);
  return leven(seenLetters, reportedLetters) <= allowedMisreads;
}

export function isSameSpawn(seen: Spawn, reported: Spawn) {
  return (
    seen.rarity === reported.rarity &&
    isSameName(seen.animal, reported.animal) &&
    isSameName(seen.zone, reported.zone)
  );
}
