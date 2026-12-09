import { realpathSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { ThemeSources } from "./plugins/theme";

const website = fileURLToPath(new URL("..", import.meta.url));

export const workspaceRoot = join(website, "..");

export const rikkaThemes: ThemeSources = {
  directory: join(workspaceRoot, "crates/graphics/rikka-theme/themes"),
  light: "rikka-light",
  dark: "rikka",
};

export const servedDirectories = [
  website,
  realpathSync(join(website, "node_modules")),
];
