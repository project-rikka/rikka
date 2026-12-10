export type Rgb = readonly [number, number, number];

export function each(values: Rgb, change: (value: number) => number): Rgb {
  return [change(values[0]), change(values[1]), change(values[2])];
}

export function channels(hex: string): Rgb {
  const at = (offset: number) =>
    parseInt(hex.slice(offset, offset + 2), 16) / 255;
  return [at(1), at(3), at(5)];
}

export function toHex(rgb: Rgb): string {
  return `#${rgb
    .map((channel) =>
      Math.round(Math.min(1, Math.max(0, channel)) * 255)
        .toString(16)
        .padStart(2, "0"),
    )
    .join("")}`;
}

export function linear(channel: number): number {
  return channel <= 0.04045
    ? channel / 12.92
    : ((channel + 0.055) / 1.055) ** 2.4;
}

export function encoded(channel: number): number {
  return channel <= 0.0031308
    ? channel * 12.92
    : 1.055 * channel ** (1 / 2.4) - 0.055;
}

export function relativeLuminance(hex: string): number {
  const [r, g, b] = each(channels(hex), linear);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
