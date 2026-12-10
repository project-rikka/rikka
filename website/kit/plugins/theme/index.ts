import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import type { Plugin } from "vite";
import { readPalette, ROLES, type Palette } from "./palette";

const MODULE = "virtual:rikka-theme";
const STYLESHEET = "virtual:rikka-theme.css";
const NAMED = "virtual:rikka-palette/";
const CATALOG = "virtual:rikka-catalog";

const SLUG = /^[a-z0-9]+(?:-[a-z0-9]+)*$/;
const THEME_FILE = ".toml";

export interface ThemeSources {
  readonly directory: string;
  readonly light: string;
  readonly dark: string;
}

export interface Palettes {
  readonly light: Palette;
  readonly dark: Palette;
}

function themePath(directory: string, slug: string): string {
  if (!SLUG.test(slug)) {
    throw new Error(`rikka-theme: ${JSON.stringify(slug)} is not a theme slug`);
  }
  return join(directory, `${slug}.toml`);
}

function readTheme(directory: string, slug: string): Palette {
  return readPalette(readFileSync(themePath(directory, slug), "utf8"), slug);
}

export function readPalettes(sources: ThemeSources): Palettes {
  const light = readTheme(sources.directory, sources.light);
  const dark = readTheme(sources.directory, sources.dark);
  if (light.variant !== "light" || dark.variant !== "dark") {
    throw new Error(
      `rikka-theme: ${light.slug} must be light and ${dark.slug} dark`,
    );
  }
  return { light, dark };
}

function catalogSlugs(sources: ThemeSources): string[] {
  const installed = readdirSync(sources.directory)
    .filter((file) => file.endsWith(THEME_FILE))
    .map((file) => file.slice(0, -THEME_FILE.length))
    .filter((slug) => slug !== sources.dark && slug !== sources.light)
    .sort();
  return [sources.dark, sources.light, ...installed];
}

export function rikkaTheme(sources: ThemeSources): Plugin {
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
      if (module === CATALOG) {
        this.addWatchFile(sources.directory);
        const palettes = catalogSlugs(sources).map((slug) => {
          this.addWatchFile(themePath(sources.directory, slug));
          return readTheme(sources.directory, slug);
        });
        return `export const palettes = ${JSON.stringify(palettes)};\n`;
      }
      if (module.startsWith(NAMED)) {
        const slug = module.slice(NAMED.length);
        this.addWatchFile(themePath(sources.directory, slug));
        return `export default ${JSON.stringify(readTheme(sources.directory, slug))};\n`;
      }
      if (module !== MODULE && module !== STYLESHEET) {
        return undefined;
      }
      this.addWatchFile(themePath(sources.directory, sources.light));
      this.addWatchFile(themePath(sources.directory, sources.dark));
      const { light, dark } = readPalettes(sources);
      return module === MODULE
        ? `export const light = ${JSON.stringify(light)};\nexport const dark = ${JSON.stringify(dark)};\n`
        : stylesheet(light, dark);
    },
  };
}

function stylesheet(light: Palette, dark: Palette): string {
  const declarations = ROLES.map(
    (role) =>
      `  --${role}: light-dark(${light.colors[role]}, ${dark.colors[role]});`,
  );
  declarations.push(
    `  --on-accent: light-dark(${light.onAccent}, ${dark.onAccent});`,
  );
  return `:root {\n${declarations.join("\n")}\n}\n`;
}
