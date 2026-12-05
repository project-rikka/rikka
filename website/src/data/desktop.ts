import { join } from "node:path";
import type { ImageMetadata } from "astro";
import ayuDark from "virtual:rikka-palette/ayu-dark";
import gruvboxLight from "virtual:rikka-palette/gruvbox-light";
import nord from "virtual:rikka-palette/nord";
import rikkaLight from "virtual:rikka-palette/rikka-light";
import type { Palette } from "../../plugins/theme/palette";

const SHOTS = "src/assets/desktop";

const shotModules = import.meta.glob<ImageMetadata>(
  "../assets/desktop/**/*.webp",
  { eager: true, import: "default" },
);

export interface Shot {
  readonly image: ImageMetadata;
  readonly file: string;
}

function shot(name: string): Shot {
  const image = shotModules[`../assets/desktop/${name}.webp`];
  if (!image) {
    throw new Error(`desktop: no screenshot named ${name}`);
  }
  return { image, file: join(process.cwd(), SHOTS, `${name}.webp`) };
}

export type Background = "solid" | "glass";

export interface Look {
  readonly id: string;
  readonly label: string;
  readonly palette: Palette;
  readonly background: Background;
  readonly shot: Shot;
  readonly alt: string;
}

function look(palette: Palette, background: Background = "solid"): Look {
  const glass = background === "glass";
  const id = glass ? `${palette.slug}-glass` : palette.slug;
  const wearing = glass ? `${palette.name} with glass` : palette.name;
  return {
    id,
    label: glass ? "Glass" : palette.name,
    palette,
    background,
    shot: shot(`themes/${id}`),
    alt: `Files and Task Manager in ${wearing}.`,
  };
}

export const looks: readonly Look[] = [
  look(rikkaLight, "glass"),
  look(rikkaLight),
  look(gruvboxLight),
  look(ayuDark),
  look(nord),
];

export type Framing = "screen" | "popup";

export type Span = "wide" | "half" | "narrow";

export interface Feature {
  readonly title: string;
  readonly summary: string;
  readonly shot: Shot;
  readonly alt: string;
  readonly framing: Framing;
  readonly span: Span;
}

export const features: readonly Feature[] = [
  {
    title: "Launcher",
    summary: "Launch apps, run commands, do quick maths and search the web.",
    shot: shot("launcher"),
    alt: "The launcher listing Files, ADE, Task Manager, Packages and Proton.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Clipboard history",
    summary: "Search and pin past copies. Kept in memory only.",
    shot: shot("clipboard"),
    alt: "The clipboard history listing three copied screenshots.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "Overview",
    summary:
      "All workspaces and windows at a glance. Also opens with a three-finger swipe.",
    shot: shot("overview"),
    alt: "The overview with workspace thumbnails above the current workspace.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Desktop widgets",
    summary:
      "Calendar, weather, media and system widgets, laid out per wallpaper.",
    shot: shot("widgets"),
    alt: "The widget editor with a wallpaper gallery and a widget list.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Emoji",
    summary: "Search in your language and type straight into the focused app.",
    shot: shot("emoji"),
    alt: "The emoji picker.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "Floating and tiling",
    summary:
      "Float and snap windows, or let them tile, with an optional scrolling layout.",
    shot: shot("windows"),
    alt: "Files and Task Manager snapped side by side.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Colour picker",
    summary: "Pick any pixel on screen and copy it in your format.",
    shot: shot("color-picker"),
    alt: "The colour picker's loupe above the picked value, edf4ff.",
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
