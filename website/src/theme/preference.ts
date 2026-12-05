import type { Palettes } from "../../plugins/theme";

export const THEME_STORAGE_KEY = "rikka-theme";

export function themeColorMetas({ light, dark }: Palettes) {
  return [light, dark].map((palette) => ({
    name: "theme-color",
    content: palette.colors.base,
    media: `(prefers-color-scheme: ${palette.variant})`,
    "data-scheme": palette.variant,
    "data-light": light.colors.base,
    "data-dark": dark.colors.base,
  }));
}
