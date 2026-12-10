import { readFileSync } from "node:fs";
import { join } from "node:path";
import { project } from "@kit/project";

const WORKSPACE = join(process.cwd(), "../..");

const LANGUAGE = "minecraft/src/main/resources/assets/rikka/lang/en_us.json";
const LOCK = "minecraft/minecraft.lock.json";
const RELEASE = "nix/dist/release.json";
const LAUNCHER = "launcher";

type Json = Readonly<Record<string, unknown>>;

function readJson(path: string): Json {
  const value: unknown = JSON.parse(
    readFileSync(join(WORKSPACE, path), "utf8"),
  );
  return object(value, path);
}

function object(value: unknown, where: string): Json {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error(`client: ${where} must be an object`);
  }
  return value as Json;
}

function string(value: unknown, where: string): string {
  if (typeof value !== "string" || value === "") {
    throw new Error(`client: ${where} must be a non-empty string`);
  }
  return value;
}

const strings = readJson(LANGUAGE);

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

const minecraft = object(readJson(LOCK)["minecraft"], `${LOCK} minecraft`);

export const game = {
  version: string(minecraft["version"], `${LOCK} minecraft.version`),
} as const;

const components = object(
  readJson(RELEASE)["components"],
  `${RELEASE} components`,
);
const launcher = object(
  components[LAUNCHER],
  `${RELEASE} components.${LAUNCHER}`,
);
const version = string(
  launcher["version"],
  `${RELEASE} components.${LAUNCHER}.version`,
);

export const release = {
  version,
  windowsDownload: `${project.repository}/releases/download/v${version}/rikka-launcher-${version}-windows-x86_64.zip`,
} as const;
