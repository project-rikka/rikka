import type { ImageMetadata } from "astro";
import ayuDark from "virtual:rikka-palette/ayu-dark";
import gruvboxLight from "virtual:rikka-palette/gruvbox-light";
import nord from "virtual:rikka-palette/nord";
import rikkaLight from "virtual:rikka-palette/rikka-light";
import type { Feature } from "@kit/blocks/FeatureGrid.astro";
import type { ShowcaseItem } from "@kit/blocks/Showcase.astro";
import { shelf } from "@kit/blocks/shots";
import type { Palette } from "@kit/plugins/theme/palette";

const shot = shelf({
  folder: "src/assets/desktop",
  modules: import.meta.glob<ImageMetadata>("/src/assets/desktop/**/*.webp", {
    eager: true,
    import: "default",
  }),
});

type Background = "solid" | "glass";

function swatch(palette: Palette, background: Background): string {
  const { base, accent } = palette.colors;
  return background === "glass"
    ? `linear-gradient(135deg, color-mix(in oklab, ${base} 35%, transparent) 50%, color-mix(in oklab, ${accent} 55%, transparent) 50%)`
    : `linear-gradient(135deg, ${base} 50%, ${accent} 50%)`;
}

function look(
  palette: Palette,
  background: Background = "solid",
): ShowcaseItem {
  const glass = background === "glass";
  const id = glass ? `${palette.slug}-glass` : palette.slug;
  const wearing = glass ? `${palette.name} with glass` : palette.name;
  return {
    id,
    label: glass ? "Glass" : palette.name,
    image: shot(`themes/${id}`).image,
    alt: `Files and Task Manager in ${wearing}.`,
    marker: swatch(palette, background),
  };
}

export const looks: readonly ShowcaseItem[] = [
  look(rikkaLight, "glass"),
  look(rikkaLight),
  look(gruvboxLight),
  look(ayuDark),
  look(nord),
];

export const features: readonly Feature[] = [
  {
    title: "Launcher",
    summary: "Launch apps, run commands, calculate and search the web.",
    shot: shot("launcher"),
    alt: "The launcher listing Files, ADE, Task Manager, Packages and Proton.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Clipboard history",
    summary: "Search and pin copied items. Stored only in memory.",
    shot: shot("clipboard"),
    alt: "The clipboard history listing three copied screenshots.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "Overview",
    summary:
      "See all workspaces and windows. Open it with a shortcut or a three-finger swipe.",
    shot: shot("overview"),
    alt: "The overview with workspace thumbnails above the current workspace.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Desktop widgets",
    summary:
      "Calendar, weather, media and system widgets, with a separate layout for each wallpaper.",
    shot: shot("widgets"),
    alt: "The widget editor with a wallpaper gallery and a widget list.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Emoji",
    summary: "Search in your language and insert into the focused app.",
    shot: shot("emoji"),
    alt: "The emoji picker.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "Floating and tiling",
    summary:
      "Use floating windows with snapping, automatic tiling or scrolling columns.",
    shot: shot("windows"),
    alt: "Files and Task Manager snapped side by side.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Color picker",
    summary: "Pick a color anywhere on screen and copy it in any format.",
    shot: shot("color-picker"),
    alt: "The color picker's loupe above the picked value, edf4ff.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "On-screen keyboard",
    summary: "A full keyboard for touch screens.",
    shot: shot("keyboard"),
    alt: "The on-screen keyboard.",
    framing: "popup",
    span: "wide",
  },
];
