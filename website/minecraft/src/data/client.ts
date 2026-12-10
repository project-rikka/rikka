import { object, readWorkspaceJson, string } from "@kit/json";
import { componentRelease } from "@kit/release";

const LANGUAGE = "minecraft/src/main/resources/assets/rikka/lang/en_us.json";
const LOCK = "minecraft/minecraft.lock.json";
const LAUNCHER = "launcher";

const strings = readWorkspaceJson(LANGUAGE);

export function translated(key: string): string {
  return string(strings[key], `${LANGUAGE} ${key}`);
}

export function menuText(key: string): string {
  return translated(`rikka.menu.${key}`);
}

const MOD_DESCRIPTION = /^rikka\.mod\.([a-z0-9_]+)\.description$/;

export const describedMods: ReadonlySet<string> = new Set(
  Object.keys(strings).flatMap((key) => {
    const id = MOD_DESCRIPTION.exec(key)?.[1];
    return id === undefined ? [] : [id];
  }),
);

const minecraft = object(
  readWorkspaceJson(LOCK)["minecraft"],
  `${LOCK} minecraft`,
);

export const game = {
  version: string(minecraft["version"], `${LOCK} minecraft.version`),
} as const;

export const release = componentRelease(LAUNCHER);
