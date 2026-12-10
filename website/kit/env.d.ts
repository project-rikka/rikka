/// <reference types="astro/client" />

declare module "virtual:rikka-theme" {
  import type { Palette } from "./plugins/theme/palette";
  export const light: Palette;
  export const dark: Palette;
}

declare module "virtual:rikka-palette/*" {
  import type { Palette } from "./plugins/theme/palette";
  const palette: Palette;
  export default palette;
}

declare module "virtual:rikka-theme.css";

declare module "virtual:rikka-catalog" {
  import type { Palette } from "./plugins/theme/palette";
  export const palettes: readonly Palette[];
}

declare module "virtual:rikka-card" {
  const text: import("./brand/card").CardText;
  export default text;
}
