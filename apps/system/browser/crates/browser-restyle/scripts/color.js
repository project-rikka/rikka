const parsedColors = new Map();
const PARSED_COLORS_KEPT = 4096;
let colorParser = null;

function parseColor(text) {
  let parsed = parsedColors.get(text);
  if (parsed === undefined) {
    const rgba = colorParser(text);
    parsed = rgba ? Ink.fromRgba(rgba) : null;
    if (parsedColors.size >= PARSED_COLORS_KEPT) {
      parsedColors.clear();
    }
    parsedColors.set(text, parsed);
  }
  return parsed;
}

function linearOf(channel) {
  return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
}

function gammaOf(channel) {
  return channel <= 0.0031308 ? 12.92 * channel : 1.055 * channel ** (1 / 2.4) - 0.055;
}

function labOfRgb(r, g, b) {
  const lr = linearOf(r);
  const lg = linearOf(g);
  const lb = linearOf(b);
  const l = Math.cbrt(0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb);
  const m = Math.cbrt(0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb);
  const s = Math.cbrt(0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb);
  return [
    0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
    1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
    0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s,
  ];
}

function linearOfLab([lightness, a, b]) {
  const l = (lightness + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (lightness - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (lightness - 0.0894841775 * a - 1.291485548 * b) ** 3;
  return [
    4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s,
  ];
}

function inGamut(linear) {
  return linear.every(channel => channel >= -0.0005 && channel <= 1.0005);
}

function lchOfLab([lightness, a, b]) {
  const chroma = Math.hypot(a, b);
  const hue = chroma < 1e-6 ? 0 : (Math.atan2(b, a) * 180) / Math.PI;
  return { lightness, chroma, hue: (hue + 360) % 360 };
}

function labOfLch({ lightness, chroma, hue }) {
  const radians = (hue * Math.PI) / 180;
  return [lightness, chroma * Math.cos(radians), chroma * Math.sin(radians)];
}

function gamutMapped(lab) {
  if (inGamut(linearOfLab(lab))) {
    return lab;
  }
  const lch = lchOfLab(lab);
  let low = 0;
  let high = lch.chroma;
  for (let step = 0; step < 16; step++) {
    const middle = (low + high) / 2;
    if (inGamut(linearOfLab(labOfLch({ ...lch, chroma: middle })))) {
      low = middle;
    } else {
      high = middle;
    }
  }
  return labOfLch({ ...lch, chroma: low });
}

function rgbOfLab(lab) {
  return linearOfLab(gamutMapped(lab)).map(channel => {
    const clamped = Math.min(1, Math.max(0, channel));
    return Math.round(gammaOf(clamped) * 255);
  });
}

class Ink {
  constructor(lab, alpha) {
    this.lab = lab;
    this.alpha = alpha;
  }

  static fromRgba({ r, g, b, a }) {
    return new Ink(labOfRgb(r / 255, g / 255, b / 255), a);
  }

  get lch() {
    return lchOfLab(this.lab);
  }

  get lightness() {
    return this.lab[0];
  }

  get chroma() {
    return Math.hypot(this.lab[1], this.lab[2]);
  }

  withLab(lab) {
    return new Ink(lab, this.alpha);
  }

  withAlpha(alpha) {
    return new Ink(this.lab, alpha);
  }

  luminance() {
    if (this.relative === undefined) {
      const [r, g, b] = linearOfLab(gamutMapped(this.lab)).map(channel => Math.min(1, Math.max(0, channel)));
      this.relative = 0.2126 * r + 0.7152 * g + 0.0722 * b;
    }
    return this.relative;
  }

  css() {
    const [r, g, b] = rgbOfLab(this.lab);
    if (this.alpha >= 1) {
      return `#${[r, g, b].map(channel => channel.toString(16).padStart(2, "0")).join("")}`;
    }
    return `rgb(${r} ${g} ${b} / ${Math.round(this.alpha * 1000) / 1000})`;
  }

  rgb() {
    return rgbOfLab(this.lab);
  }
}

function contrast(first, second) {
  const a = first.luminance();
  const b = second.luminance();
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

function mixLab(from, to, amount) {
  return from.map((channel, at) => channel + (to[at] - channel) * amount);
}

function hueDistance(from, to) {
  return ((((to - from) % 360) + 540) % 360) - 180;
}

function clamp(value, low, high) {
  return Math.min(high, Math.max(low, value));
}

function inkOfHex(hex) {
  const ink = parseColor(String(hex));
  if (!ink) {
    throw new Error(`the theme names an invalid colour ${hex}`);
  }
  return ink;
}
