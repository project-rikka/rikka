import { channels, each, encoded, linear, toHex, type Rgb } from "./color";
import { contrastingText, type Palette } from "./palette";
import type { Variant } from "./variant";

export interface ToolkitColors {
  readonly background: string;
  readonly surface: string;
  readonly surfaceVariant: string;
  readonly text: string;
  readonly textMuted: string;
  readonly accent: string;
  readonly onAccent: string;
  readonly selection: string;
  readonly onSelection: string;
  readonly outline: string;
}

interface ToneSteps {
  readonly surface: number;
  readonly variant: number;
  readonly selection: number;
}

const STEPS: Readonly<Record<Variant, ToneSteps>> = {
  light: { surface: 2, variant: 4, selection: -8 },
  dark: { surface: 3, variant: 7, selection: 18 },
};

const SELECTION_CHROMA = 20;

const WHITE = { x: 0.95047, y: 1, z: 1.08883 };

const GAMUT_STEPS = 24;

interface Lab {
  readonly l: number;
  readonly a: number;
  readonly b: number;
}

function labFunction(t: number): number {
  return t > 216 / 24389 ? Math.cbrt(t) : ((24389 / 27) * t + 16) / 116;
}

function labInverse(t: number): number {
  return t ** 3 > 216 / 24389 ? t ** 3 : (116 * t - 16) / (24389 / 27);
}

function toLab(hex: string): Lab {
  const [r, g, b] = each(channels(hex), linear);
  const x = (0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / WHITE.x;
  const y = (0.2126729 * r + 0.7151522 * g + 0.072175 * b) / WHITE.y;
  const z = (0.0193339 * r + 0.119192 * g + 0.9503041 * b) / WHITE.z;
  const [fx, fy, fz] = each([x, y, z], labFunction);
  return { l: 116 * fy - 16, a: 500 * (fx - fy), b: 200 * (fy - fz) };
}

function toRgb({ l, a, b }: Lab): Rgb {
  const fy = (l + 16) / 116;
  const x = labInverse(fy + a / 500) * WHITE.x;
  const y = labInverse(fy) * WHITE.y;
  const z = labInverse(fy - b / 200) * WHITE.z;
  return each(
    [
      3.2404542 * x - 1.5371385 * y - 0.4985314 * z,
      -0.969266 * x + 1.8760108 * y + 0.041556 * z,
      0.0556434 * x - 0.2040259 * y + 1.0572252 * z,
    ],
    encoded,
  );
}

function inGamut(rgb: Rgb): boolean {
  return rgb.every((channel) => channel >= -1e-4 && channel <= 1 + 1e-4);
}

function solve(hue: Lab, chroma: number, tone: number): string {
  const own = Math.hypot(hue.a, hue.b);
  const direction =
    own === 0 ? { a: 0, b: 0 } : { a: hue.a / own, b: hue.b / own };
  const at = (share: number) =>
    toRgb({
      l: tone,
      a: direction.a * chroma * share,
      b: direction.b * chroma * share,
    });
  if (inGamut(at(1))) {
    return toHex(at(1));
  }
  let low = 0;
  let high = 1;
  for (let step = 0; step < GAMUT_STEPS; step++) {
    const middle = (low + high) / 2;
    if (inGamut(at(middle))) {
      low = middle;
    } else {
      high = middle;
    }
  }
  return toHex(at(low));
}

function clampedTone(tone: number): number {
  return Math.min(100, Math.max(0, tone));
}

function offsetTone(ground: number, step: number): number {
  const target = ground + step;
  return target >= 0 && target <= 100 ? target : ground - step;
}

function withTone(color: string, tone: number): string {
  const lab = toLab(color);
  return solve(lab, Math.hypot(lab.a, lab.b), Math.round(clampedTone(tone)));
}

function layer(color: string, ground: string, step: number): string {
  const groundTone = toLab(ground).l;
  const rises = toLab(color).l > groundTone;
  return withTone(color, offsetTone(groundTone, rises ? step : -step));
}

function selection(
  background: string,
  variant: Variant,
  accent: string,
): string {
  const tone = offsetTone(toLab(background).l, STEPS[variant].selection);
  const lab = toLab(accent);
  return solve(
    lab,
    Math.min(Math.hypot(lab.a, lab.b), SELECTION_CHROMA),
    clampedTone(tone),
  );
}

export function toolkitColors(palette: Palette): ToolkitColors {
  const { colors, variant } = palette;
  const steps = STEPS[variant];
  const chosen = selection(colors.base, variant, colors.accent);
  return {
    background: colors.base,
    surface: layer(colors.surface, colors.base, steps.surface),
    surfaceVariant: layer(colors.overlay, colors.base, steps.variant),
    text: colors.text,
    textMuted: colors.muted,
    accent: colors.accent,
    onAccent: palette.onAccent,
    selection: chosen,
    onSelection: contrastingText(chosen, colors.crust, colors.text),
    outline: colors.border,
  };
}
