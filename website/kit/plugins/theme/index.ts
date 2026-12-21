import { readFileSync, statSync } from "node:fs";
import type { Plugin } from "vite";
import { parseCatalog, ROLES, type Palette } from "./palette";

const MODULE = "virtual:rikka-theme";
const STYLESHEET = "virtual:rikka-theme.css";
const NAMED = "virtual:rikka-palette/";
const CATALOG = "virtual:rikka-catalog";

export interface ThemeSources {
  readonly palettes: string;
  readonly light: string;
  readonly dark: string;
}

export interface Palettes {
  readonly light: Palette;
  readonly dark: Palette;
}

function catalog(sources: ThemeSources): Palette[] {
  return parseCatalog(readFileSync(sources.palettes, "utf8"));
}

function cachedCatalog(sources: ThemeSources): () => Palette[] {
  let cached:
    { readonly modified: number; readonly palettes: Palette[] } | undefined;
  return () => {
    const modified = statSync(sources.palettes).mtimeMs;
    if (cached?.modified !== modified) {
      cached = { modified, palettes: catalog(sources) };
    }
    return cached.palettes;
  };
}

function named(palettes: readonly Palette[], slug: string): Palette {
  const palette = palettes.find((palette) => palette.slug === slug);
  if (palette === undefined) {
    throw new Error(`rikka-theme: no built-in theme ${JSON.stringify(slug)}`);
  }
  return palette;
}

function house(sources: ThemeSources, palettes: readonly Palette[]): Palettes {
  const light = named(palettes, sources.light);
  const dark = named(palettes, sources.dark);
  if (light.variant !== "light" || dark.variant !== "dark") {
    throw new Error(
      `rikka-theme: ${light.slug} must be light and ${dark.slug} dark`,
    );
  }
  return { light, dark };
}

export function readPalettes(sources: ThemeSources): Palettes {
  return house(sources, catalog(sources));
}

export function rikkaTheme(sources: ThemeSources): Plugin {
  const palettesOf = cachedCatalog(sources);
  return {
    name: "rikka-theme",
    resolveId(id) {
      return id === MODULE ||
        id === STYLESHEET ||
        id === CATALOG ||
        id.startsWith(NAMED)
        ? `\0${id}`
        : undefined;
    },
    load(id) {
      if (!id.startsWith("\0")) {
        return undefined;
      }
      const module = id.slice(1);
      if (
        module !== MODULE &&
        module !== STYLESHEET &&
        module !== CATALOG &&
        !module.startsWith(NAMED)
      ) {
        return undefined;
      }
      this.addWatchFile(sources.palettes);
      const palettes = palettesOf();
      if (module === CATALOG) {
        return `export const palettes = ${JSON.stringify(palettes)};\n`;
      }
      if (module.startsWith(NAMED)) {
        const palette = named(palettes, module.slice(NAMED.length));
        return `export default ${JSON.stringify(palette)};\n`;
      }
      const { light, dark } = house(sources, palettes);
      return module === MODULE
        ? `export const light = ${JSON.stringify(light)};\nexport const dark = ${JSON.stringify(dark)};\n`
        : stylesheet(light, dark);
    },
  };
}

function stylesheet(light: Palette, dark: Palette): string {
  const variable = (name: string, pick: (palette: Palette) => string) =>
    `  --${name}: light-dark(${pick(light)}, ${pick(dark)});`;
  const declarations = [
    ...ROLES.map((role) => variable(role, (palette) => palette.colors[role])),
    variable("on-accent", (palette) => palette.toolkit.onAccent),
    variable("surface-variant", (palette) => palette.toolkit.surfaceVariant),
  ];
  return `:root {\n${declarations.join("\n")}\n}\n`;
}
