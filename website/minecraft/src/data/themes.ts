import { palettes } from "virtual:rikka-catalog";
import { dark, light } from "virtual:rikka-theme";
import type { Palette } from "@kit/plugins/theme/palette";
import { toolkitColors, type ToolkitColors } from "@kit/plugins/theme/toolkit";
import type { Variant } from "@kit/plugins/theme/variant";
import { menuText } from "./client";
import { themeAccentEnd } from "./hud";

export const DESKTOP_THEME = "desktop";

export interface ClientColors extends ToolkitColors {
  readonly accentEnd: string;
}

export interface MenuTheme {
  readonly slug: string;
  readonly name: string;
  readonly variant: Variant;
  readonly colors: ClientColors;
}

function clientColors(palette: Palette): ClientColors {
  const colors = toolkitColors(palette);
  return { ...colors, accentEnd: themeAccentEnd(colors.accent) };
}

export const menuThemes: readonly MenuTheme[] = palettes.map((palette) => ({
  slug: palette.slug,
  name: palette.name,
  variant: palette.variant,
  colors: clientColors(palette),
}));

export const desktopThemeName = menuText("themes.desktop");

const PROPERTIES: Readonly<Record<keyof ClientColors, string>> = {
  background: "--client-background",
  surface: "--client-surface",
  surfaceVariant: "--client-variant",
  text: "--client-text",
  textMuted: "--client-muted",
  accent: "--client-accent",
  accentEnd: "--client-accent-end",
  onAccent: "--client-on-accent",
  selection: "--client-selection",
  onSelection: "--client-on-selection",
  outline: "--client-outline",
};

const ROLES = Object.keys(PROPERTIES) as (keyof ClientColors)[];

export const clientColorProperties: readonly string[] =
  Object.values(PROPERTIES);

function declarations(value: (role: keyof ClientColors) => string): string {
  return ROLES.map((role) => `${PROPERTIES[role]}: ${value(role)};`).join(" ");
}

const desktop = { light: clientColors(light), dark: clientColors(dark) };

export const desktopDeclarations = declarations(
  (role) => `light-dark(${desktop.light[role]}, ${desktop.dark[role]})`,
);

export function themeDeclarations(theme: MenuTheme): string {
  return `color-scheme: ${theme.variant}; ${declarations((role) => theme.colors[role])}`;
}
