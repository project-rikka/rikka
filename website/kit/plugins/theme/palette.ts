import { object } from "../../json";
import { isVariant, type Variant } from "./variant";

export const ROLES = [
  "base",
  "surface",
  "overlay",
  "border",
  "text",
  "subtext",
  "muted",
  "cursor",
  "accent",
  "error",
  "warning",
  "success",
  "red",
  "orange",
  "yellow",
  "green",
  "cyan",
  "blue",
  "purple",
  "magenta",
] as const;

export type Role = (typeof ROLES)[number];

export const TOOLKIT_ROLES = [
  "background",
  "surface",
  "surfaceVariant",
  "text",
  "textMuted",
  "accent",
  "onAccent",
  "selection",
  "onSelection",
  "outline",
] as const;

export type ToolkitColors = Readonly<
  Record<(typeof TOOLKIT_ROLES)[number], string>
>;

export const TOKENS = [
  "comment",
  "keyword",
  "operator",
  "punctuation",
  "string",
  "escape",
  "number",
  "constant",
  "function",
  "type",
  "variable",
  "property",
  "parameter",
  "attribute",
  "tag",
  "namespace",
  "error",
] as const;

export type Token = (typeof TOKENS)[number];

export interface Palette {
  readonly slug: string;
  readonly name: string;
  readonly variant: Variant;
  readonly colors: Readonly<Record<Role, string>>;
  readonly toolkit: ToolkitColors;
  readonly syntax: Readonly<Record<Token, string>>;
}

const HEX = /^#[0-9a-f]{6}$/;

function table<K extends string>(
  slug: string,
  name: string,
  value: unknown,
  keys: readonly K[],
): Record<K, string> {
  const entries = object(value, `theme ${slug}: ${name}`);
  return Object.fromEntries(
    keys.map((key) => {
      const color = entries[key];
      if (typeof color !== "string" || !HEX.test(color)) {
        throw new Error(`theme ${slug}: ${name}.${key} must be #rrggbb`);
      }
      return [key, color];
    }),
  ) as Record<K, string>;
}

function readPalette(value: unknown): Palette {
  const theme = object(value, "rikka-theme: a palette");
  const slug = theme["slug"];
  const name = theme["name"];
  const variant = theme["variant"];
  if (typeof slug !== "string" || typeof name !== "string") {
    throw new Error("rikka-theme: a palette has no slug or name");
  }
  if (!isVariant(variant)) {
    throw new Error(`theme ${slug}: variant must be light or dark`);
  }
  return {
    slug,
    name,
    variant,
    colors: table(slug, "colors", theme["colors"], ROLES),
    toolkit: table(slug, "toolkit", theme["toolkit"], TOOLKIT_ROLES),
    syntax: table(slug, "syntax", theme["syntax"], TOKENS),
  };
}

export function parseCatalog(source: string): Palette[] {
  const catalog = object(JSON.parse(source), "rikka-theme: palettes.json");
  if (!Array.isArray(catalog["themes"])) {
    throw new Error("rikka-theme: palettes.json lists no themes");
  }
  return catalog["themes"].map(readPalette);
}
