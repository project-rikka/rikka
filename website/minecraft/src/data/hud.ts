import { channels, toHex, type Rgb } from "@kit/plugins/theme/color";
import { menuText, translated } from "./client";

const THEME_TURN = 0.12;

function hsvToRgb(hue: number, saturation: number, value: number): Rgb {
  const sector = Math.floor(hue * 6) % 6;
  const fraction = hue * 6 - Math.floor(hue * 6);
  const p = value * (1 - saturation);
  const q = value * (1 - fraction * saturation);
  const t = value * (1 - (1 - fraction) * saturation);
  const sectors: readonly Rgb[] = [
    [value, t, p],
    [q, value, p],
    [p, value, t],
    [p, q, value],
    [t, p, value],
    [value, p, q],
  ];
  return sectors[sector]!;
}

export function themeAccentEnd(accent: string): string {
  const [r, g, b] = channels(accent);
  const max = Math.max(r, g, b);
  const chroma = max - Math.min(r, g, b);
  const wrap = (value: number, period: number) =>
    ((value % period) + period) % period;
  const sector =
    chroma <= 0
      ? 0
      : max === r
        ? wrap((g - b) / chroma, 6)
        : max === g
          ? (b - r) / chroma + 2
          : (r - g) / chroma + 4;
  const hue = wrap(sector / 6 + THEME_TURN, 1);
  return toHex(hsvToRgb(hue, max > 0 ? chroma / max : 0, max));
}

type Fill =
  | { readonly kind: "none" }
  | { readonly kind: "solid"; readonly argb: number }
  | { readonly kind: "accent" | "theme"; readonly opacity: number };

type Outline =
  | { readonly kind: "none" }
  | { readonly kind: "solid"; readonly argb: number; readonly width: number }
  | { readonly kind: "accent"; readonly width: number };

type Shadow =
  | { readonly kind: "none" }
  | { readonly kind: "shadow" | "glow"; readonly strength: number };

type Surface = "none" | "blur" | "liquid" | "theme";

type Ink = "white" | "accent" | "theme";

interface Preset {
  readonly surface: Surface;
  readonly fill: Fill;
  readonly outline: Outline;
  readonly shadow: Shadow;
  readonly ink: Ink;
  readonly textShadow: boolean;
  readonly radius: number;
}

const ACCENT_OUTLINE_WIDTH = 1.5;
const ROUNDED = 9;
const SHADOW_SIZE = 12;
const SHADOW_DROP = 0.2;
const GLASS_BLUR = { blur: 14, liquid: 6, theme: 14 } as const;
const TEXT_SHADOW = "rgb(0 0 0 / 0.55)";

const PRESET: Preset = {
  surface: "none",
  fill: { kind: "none" },
  outline: { kind: "none" },
  shadow: { kind: "none" },
  ink: "white",
  textShadow: false,
  radius: ROUNDED,
};

const preset = (changes: Partial<Preset>): Preset => ({
  ...PRESET,
  ...changes,
});

const solid = (argb: number): Fill => ({ kind: "solid", argb });

const accentOutline: Outline = { kind: "accent", width: ACCENT_OUTLINE_WIDTH };

const TEMPLATES = {
  blur: preset({ surface: "blur", fill: solid(0x40000000) }),
  liquid: preset({
    surface: "liquid",
    fill: solid(0x1f000000),
    outline: { kind: "solid", argb: 0x2effffff, width: 1 },
  }),
  theme: preset({
    surface: "theme",
    fill: { kind: "theme", opacity: 0.75 },
    shadow: { kind: "shadow", strength: 0.25 },
    ink: "theme",
  }),
  minecraft: preset({ fill: solid(0x66000000), textShadow: true, radius: 0 }),
  normal: preset({
    fill: { kind: "accent", opacity: 0.86 },
    shadow: { kind: "shadow", strength: 0.35 },
  }),
  glow: preset({
    fill: { kind: "accent", opacity: 0.86 },
    shadow: { kind: "glow", strength: 0.6 },
  }),
  outline: preset({
    fill: solid(0x64000000),
    outline: accentOutline,
    shadow: { kind: "shadow", strength: 0.35 },
  }),
  outline_glow: preset({
    fill: solid(0x64000000),
    outline: accentOutline,
    shadow: { kind: "glow", strength: 0.6 },
  }),
  vanilla: preset({
    fill: solid(0x64000000),
    shadow: { kind: "shadow", strength: 0.35 },
  }),
  vanilla_glow: preset({
    fill: solid(0x64000000),
    shadow: { kind: "glow", strength: 0.6 },
  }),
  shadow: preset({ shadow: { kind: "shadow", strength: 0.45 } }),
  dark: preset({
    fill: solid(0xdc141414),
    shadow: { kind: "shadow", strength: 0.35 },
    ink: "accent",
  }),
  light: preset({
    fill: solid(0xdcf0f0f0),
    shadow: { kind: "shadow", strength: 0.25 },
    ink: "accent",
  }),
} as const satisfies Readonly<Record<string, Preset>>;

export type TemplateId = keyof typeof TEMPLATES;

export const DEFAULT_TEMPLATE: TemplateId = "blur";

export interface Template {
  readonly id: TemplateId;
  readonly name: string;
}

export const templates: readonly Template[] = (
  Object.keys(TEMPLATES) as TemplateId[]
).map((id) => ({ id, name: menuText(`hud.template.${id}`) }));

const ACCENTS = {
  mint: [0xaaffa9, 0x11ffbd],
  reef: [0x00d2ff, 0x3a7bd5],
  amin: [0x8e2de2, 0x4a00e0],
  sublime: [0xfc466b, 0x3f5efb],
  timber: [0xfc00ff, 0x00dbde],
  magic: [0x59c173, 0x5d26c1],
  sunset: [0xb92b27, 0x1565c0],
  mango: [0xf09819, 0xedde5d],
  orange: [0xffb75e, 0xed8f03],
  crimson: [0xed213a, 0x93291e],
  blossom: [0x800080, 0xffc0cb],
  peach: [0xf2709c, 0xff9472],
  abyss: [0x0f2027, 0x2c5364],
} as const satisfies Readonly<Record<string, readonly [number, number]>>;

export const THEME_ACCENT = "theme";

export interface Accent {
  readonly id: string;
  readonly name: string;
  readonly start: string;
  readonly end: string;
}

const rgbHex = (rgb: number) => `#${rgb.toString(16).padStart(6, "0")}`;

export const themeAccentName = translated(
  `rikka.preference.hud_accent.${THEME_ACCENT}`,
);

export const accents: readonly Accent[] = Object.entries(ACCENTS).map(
  ([id, [start, end]]) => ({
    id,
    name: translated(`rikka.preference.hud_accent.${id}`),
    start: rgbHex(start),
    end: rgbHex(end),
  }),
);

export const samples = {
  fps: menuText("hud.sample.fps"),
  ping: menuText("hud.sample.ping"),
  clock: menuText("hud.sample.clock"),
} as const;

function argb(value: number, share = 1): string {
  const alpha = ((value >>> 24) & 0xff) / 255;
  const channel = (shift: number) => (value >>> shift) & 0xff;
  return `rgb(${channel(16)} ${channel(8)} ${channel(0)} / ${Number((alpha * share).toFixed(3))})`;
}

function faded(variable: string, share: number): string {
  return `color-mix(in srgb, var(${variable}) ${Math.round(share * 100)}%, transparent)`;
}

function accentGradient(share: number): string {
  return `linear-gradient(var(--hud-angle), ${faded("--hud-start", share)}, ${faded("--hud-end", share)})`;
}

function background({ fill }: Preset): string {
  switch (fill.kind) {
    case "none":
      return "transparent";
    case "solid":
      return argb(fill.argb);
    case "accent":
      return accentGradient(fill.opacity);
    case "theme":
      return faded("--client-surface", fill.opacity);
  }
}

function backdrop({ surface }: Preset): string {
  switch (surface) {
    case "none":
      return "none";
    case "liquid":
      return `blur(${GLASS_BLUR.liquid}px) saturate(1.2) brightness(1.1)`;
    case "blur":
    case "theme":
      return `blur(${GLASS_BLUR[surface]}px)`;
  }
}

function border({ outline }: Preset): {
  ring: string;
  frame: string;
  width: number;
} {
  switch (outline.kind) {
    case "none":
      return { ring: "transparent", frame: "none", width: 0 };
    case "solid":
      return { ring: argb(outline.argb), frame: "none", width: outline.width };
    case "accent":
      return {
        ring: "transparent",
        frame: accentGradient(1),
        width: outline.width,
      };
  }
}

const NO_SHADOW = "0 0 0 transparent";

function shadows({ shadow }: Preset): {
  drop: string;
  glow: string;
  glowOpacity: number;
} {
  switch (shadow.kind) {
    case "none":
      return { drop: NO_SHADOW, glow: "none", glowOpacity: 0 };
    case "shadow":
      return {
        drop: `0 ${SHADOW_SIZE * SHADOW_DROP}px ${SHADOW_SIZE}px rgb(0 0 0 / ${shadow.strength})`,
        glow: "none",
        glowOpacity: 0,
      };
    case "glow":
      return {
        drop: NO_SHADOW,
        glow: accentGradient(1),
        glowOpacity: shadow.strength,
      };
  }
}

function ink({ ink }: Preset): { color: string; text: string; fill: string } {
  switch (ink) {
    case "white":
      return { color: "#ffffff", text: "currentColor", fill: "none" };
    case "theme":
      return {
        color: "var(--client-text)",
        text: "currentColor",
        fill: "none",
      };
    case "accent":
      return {
        color: "var(--hud-start)",
        text: "transparent",
        fill: "linear-gradient(var(--hud-angle), var(--hud-start), var(--hud-end))",
      };
  }
}

function lookDeclarations(look: Preset): string {
  const ring = border(look);
  const shade = shadows(look);
  const text = ink(look);
  return [
    `--pill-background: ${background(look)}`,
    `--pill-backdrop: ${backdrop(look)}`,
    `--pill-ring: ${ring.ring}`,
    `--pill-ring-width: ${ring.width}px`,
    `--pill-frame: ${ring.frame}`,
    `--pill-shadow: ${shade.drop}`,
    `--pill-glow: ${shade.glow}`,
    `--pill-glow-opacity: ${shade.glowOpacity}`,
    `--pill-ink: ${text.color}`,
    `--pill-text: ${text.text}`,
    `--pill-text-fill: ${text.fill}`,
    `--pill-text-shadow: ${look.textShadow ? `1px 1px 0 ${TEXT_SHADOW}` : "none"}`,
    `--pill-icon-filter: ${look.textShadow ? `drop-shadow(1px 1px 0 ${TEXT_SHADOW})` : "none"}`,
    `--pill-radius: ${look.radius}px`,
  ].join("; ");
}

export function hudStylesheet(): string {
  const looks = (Object.entries(TEMPLATES) as [TemplateId, Preset][]).map(
    ([id, look]) =>
      `[data-hud-look="${id}"], [data-hud-region]:has(input[data-hud-template][value="${id}"]:checked) [data-hud-worn] { ${lookDeclarations(look)}; }`,
  );
  const tints = accents.map(
    (accent) =>
      `[data-hud-region]:has(input[data-hud-accent][value="${accent.id}"]:checked) { --hud-start: ${accent.start}; --hud-end: ${accent.end}; }`,
  );
  return [...looks, ...tints].join("\n");
}
