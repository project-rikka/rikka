const Role = Object.freeze({
  Background: "bg",
  Text: "fg",
  Border: "bd",
  Shadow: "sh",
});

const NEUTRAL_CHROMA = 0.035;
const OVERLAY_ALPHA = 0.7;
const TINT_ALPHA = 0.25;
const LIGHT_LABEL = 3;
const LOGO_CONTRAST = 3;
const FULL_INK = 0.8;
const ON_FILL = 1.6;
const SHAPE_CONTRAST = 3;
const CHROMA_GROWTH = 1.25;
const WHITE = [1, 0, 0];
const BLACK = [0, 0, 0];
const CRUST_DEPTH = 0.1;
const BEYOND_CANVAS = 0.15;
const HUE_KEPT = 0.3;
const ACCENT_FAMILY = 28;
const REFERENCE_CHROMA = 0.15;
const TEXT_CONTRAST = 4.5;
const BORDER_CONTRAST = 1.6;
const LEGIBILITY_STEPS = 30;
const PALE_FILL = 0.25;
const MAPPED_KEPT = 8192;

class Theme {
  constructor(options) {
    this.dark = Boolean(options.dark);
    this.background = inkOfHex(options.background);
    this.surface = inkOfHex(options.surface);
    this.surfaceVariant = inkOfHex(options.surfaceVariant);
    this.outline = inkOfHex(options.outline);
    this.textMuted = inkOfHex(options.textMuted);
    this.text = inkOfHex(options.text);
    this.accent = inkOfHex(options.accent);
    this.span = this.text.lightness - this.background.lightness;
    const position = ink => clamp((ink.lightness - this.background.lightness) / this.span, 0, 1);
    const stops = [this.surface, this.surfaceVariant, this.outline, this.textMuted]
      .map(ink => ({ t: position(ink), lab: ink.lab }))
      .sort((first, second) => first.t - second.t);
    this.ramp = [{ t: 0, lab: this.background.lab }];
    for (const stop of stops) {
      if (stop.t > this.ramp.at(-1).t + 0.01 && stop.t < 0.99) {
        this.ramp.push(stop);
      }
    }
    this.ramp.push({ t: 1, lab: this.text.lab });
    const surfaces = position(this.surfaceVariant);
    this.surfaceCeiling = clamp(surfaces * 2.5, 0.18, 0.34);
    this.textFloor = clamp(position(this.textMuted) - 0.12, 0.42, 0.8);
    this.borderLow = clamp(surfaces, 0.06, 0.3);
    this.borderHigh = clamp(position(this.outline) + 0.15, this.borderLow + 0.1, 0.7);
    const hues = options.hues ?? {};
    this.anchors = [this.accent, ...Object.values(hues).map(inkOfHex)]
      .filter(ink => ink.chroma >= NEUTRAL_CHROMA)
      .map(ink => ({ ink, lch: ink.lch, reference: { chroma: REFERENCE_CHROMA, lightness: null } }));
  }

  neutral(t) {
    if (t <= 0) {
      const [lightness, a, b] = this.background.lab;
      return [clamp(lightness + t * Math.sign(this.span) * Math.abs(this.span) * 0.6, 0.02, 0.995), a, b];
    }
    for (let at = 1; at < this.ramp.length; at++) {
      const low = this.ramp[at - 1];
      const high = this.ramp[at];
      if (t <= high.t) {
        return mixLab(low.lab, high.lab, (t - low.t) / (high.t - low.t));
      }
    }
    return this.text.lab;
  }
}

class Page {
  constructor({ canvas, ink, adaptive, accent }) {
    this.canvas = canvas;
    this.ink = ink;
    this.adaptive = adaptive;
    this.accent = accent;
  }

  static plain() {
    return new Page({
      canvas: parseColor("#ffffff"),
      ink: parseColor("#000000"),
      adaptive: false,
      accent: null,
    });
  }

  get dark() {
    return this.canvas.lightness < 0.6;
  }

  inkness(lightness) {
    const span = this.canvas.lightness - this.ink.lightness;
    const reach = Math.abs(span) < 0.3 ? Math.sign(span || 1) * 0.3 : span;
    return (this.canvas.lightness - lightness) / reach;
  }

  sameAs(other) {
    return (
      this.dark === other.dark &&
      this.adaptive === other.adaptive &&
      Math.abs(this.canvas.lightness - other.canvas.lightness) < 0.04 &&
      Math.abs(this.ink.lightness - other.ink.lightness) < 0.08 &&
      (this.accent?.hue ?? null) === (other.accent?.hue ?? null)
    );
  }
}

class Mapper {
  constructor(theme, page, keepHues = false) {
    this.theme = theme;
    this.page = page;
    this.keepHues = keepHues;
    this.invert = page.dark !== theme.dark;
    this.mapped = new Map();
    this.accentAnchor = page.accent
      ? { ink: theme.accent, lch: theme.accent.lch, reference: page.accent }
      : null;
  }

  map(ink, role, label = null) {
    if (ink.alpha === 0) {
      return ink;
    }
    const paired = role === Role.Background ? label : null;
    const key = `${role}${ink.lab.join(",")},${ink.alpha}${paired ? `|${paired.lab.join(",")}` : ""}`;
    let mapped = this.mapped.get(key);
    if (!mapped) {
      mapped = this.#map(ink, role, paired);
      if (this.mapped.size >= MAPPED_KEPT) {
        this.mapped.clear();
      }
      this.mapped.set(key, mapped);
    }
    return mapped;
  }

  #map(ink, role, label) {
    const neutral = ink.chroma < NEUTRAL_CHROMA;
    const u = this.page.inkness(ink.lightness);
    if (role === Role.Shadow) {
      if (!neutral) {
        return this.#chromatic(ink, role, u);
      }
      return u < 0.5 ? ink.withLab(this.theme.neutral(this.position(Role.Border, u))) : ink;
    }
    if (neutral && role === Role.Text) {
      const seen = ink.alpha < 1 ? new Ink(mixLab(this.page.canvas.lab, ink.lab, ink.alpha), 1) : ink;
      const inkness = this.page.inkness(seen.lightness);
      return this.#legibleText(new Ink(this.theme.neutral(this.position(role, inkness)), 1), seen, inkness);
    }
    const scrim = role === Role.Background && ink.alpha > TINT_ALPHA && ink.lightness < 0.5;
    if (neutral && scrim && ink.alpha < OVERLAY_ALPHA && u > 0.5) {
      return ink;
    }
    if (neutral && this.invert && ink.alpha < OVERLAY_ALPHA) {
      return (u <= 0.5 ? this.theme.background : this.theme.text).withAlpha(ink.alpha);
    }
    if (neutral) {
      const mapped = ink.withLab(this.theme.neutral(this.position(role, u)));
      if (role !== Role.Background || this.invert || u <= 0.5) {
        return mapped;
      }
      const kept = Math.min(contrast(ink.withAlpha(1), this.page.canvas), TEXT_CONTRAST);
      return this.legible(mapped, kept, this.theme.background);
    }
    return this.#chromatic(ink, role, u, label);
  }

  position(role, u) {
    const theme = this.theme;
    if (!this.invert) {
      return clamp(role === Role.Text ? u / FULL_INK : u, -BEYOND_CANVAS, 1);
    }
    const inkness = clamp(u, 0, 1);
    switch (role) {
      case Role.Background: {
        const peak = theme.surfaceCeiling;
        return inkness <= 0.5 ? Math.sqrt(2 * inkness) * peak : peak - (inkness - 0.5) * 2 * (peak + CRUST_DEPTH);
      }
      case Role.Text:
        return theme.textFloor + (1 - theme.textFloor) * Math.abs(2 * inkness - 1);
      default:
        return theme.borderLow + (theme.borderHigh - theme.borderLow) * inkness;
    }
  }

  #anchorFor(lch) {
    if (this.accentAnchor && Math.abs(hueDistance(this.page.accent.hue, lch.hue)) <= ACCENT_FAMILY) {
      return this.accentAnchor;
    }
    let below = null;
    let above = null;
    for (const anchor of this.theme.anchors) {
      const away = hueDistance(lch.hue, anchor.lch.hue);
      if (away <= 0 && (!below || away > below.away)) {
        below = { anchor, away };
      }
      if (away >= 0 && (!above || away < above.away)) {
        above = { anchor, away };
      }
    }
    if (!below || !above || below.anchor === above.anchor) {
      return (below ?? above)?.anchor ?? null;
    }
    const span = above.away - below.away;
    const share = span > 0 ? -below.away / span : 0;
    const from = below.anchor.lch;
    const to = above.anchor.lch;
    const blended = {
      lightness: from.lightness + (to.lightness - from.lightness) * share,
      chroma: from.chroma + (to.chroma - from.chroma) * share,
      hue: (from.hue + hueDistance(from.hue, to.hue) * share + 360) % 360,
    };
    return { ink: new Ink(labOfLch(blended), 1), lch: blended, reference: below.anchor.reference };
  }

  #chromatic(ink, role, u, label = null) {
    const lch = ink.lch;
    if (this.keepHues) {
      return this.legible(ink, Math.min(contrast(ink.withAlpha(1), this.page.canvas), LOGO_CONTRAST));
    }
    const anchor = this.#anchorFor(lch);
    if (!anchor) {
      const lightness = this.theme.neutral(this.position(role, u))[0];
      const kept = ink.withLab(labOfLch({ ...lch, lightness }));
      return role === Role.Text ? this.#legibleText(kept, ink.withAlpha(1), u) : kept;
    }
    const hue = anchor.lch.hue + hueDistance(anchor.lch.hue, lch.hue) * HUE_KEPT;
    let chroma = Math.min(anchor.lch.chroma * clamp(lch.chroma / anchor.reference.chroma, 0, 1.25), lch.chroma * CHROMA_GROWTH);
    if (role === Role.Shadow) {
      return ink.withLab(labOfLch({ lightness: lch.lightness, chroma: Math.min(chroma, lch.chroma), hue }));
    }
    let lightness;
    if (!this.invert || role === Role.Background) {
      lightness = this.theme.neutral(this.position(role, u))[0];
      if (this.invert && u < PALE_FILL) {
        chroma *= 0.45;
      }
    } else {
      lightness = anchor.lch.lightness;
      if (role === Role.Border) {
        lightness += (this.theme.background.lightness - lightness) * 0.25;
      }
    }
    let lab = labOfLch({ lightness, chroma, hue });
    const likeness = this.#likeness(lch, anchor);
    if (likeness > 0 && (role !== Role.Background || !this.invert)) {
      lab = mixLab(lab, anchor.ink.lab, likeness * 0.85);
    }
    const mapped = ink.withLab(lab);
    switch (role) {
      case Role.Text:
        return this.#legibleText(mapped, ink.withAlpha(1), u);
      case Role.Border:
        return this.legible(mapped, BORDER_CONTRAST);
      default: {
        const opaque = ink.withAlpha(1);
        const white = new Ink(WHITE, 1);
        const guessed = contrast(opaque, white) >= LIGHT_LABEL ? white : new Ink(BLACK, 1);
        const original = label && label.alpha > 0.5 ? label.withAlpha(1) : guessed;
        const kept = Math.min(contrast(opaque, original), TEXT_CONTRAST);
        const shape = Math.min(contrast(opaque, this.page.canvas), SHAPE_CONTRAST);
        const visible = this.legible(mapped, shape, this.theme.background);
        return this.legible(visible, kept, this.map(original, Role.Text));
      }
    }
  }

  #likeness(lch, anchor) {
    if (anchor !== this.accentAnchor) {
      return 0;
    }
    const reference = anchor.reference;
    const chroma = clamp(lch.chroma / reference.chroma, 0, 1);
    const near = clamp(1 - Math.abs(lch.lightness - reference.lightness) / 0.22, 0, 1);
    return chroma * near;
  }

  keepingHues() {
    return new Mapper(this.theme, this.page, true);
  }

  #legibleText(mapped, original, inkness) {
    const onFill = !this.invert && inkness < 0.5 && contrast(original, this.page.canvas) < ON_FILL;
    const reference = onFill ? this.page.ink : this.page.canvas;
    const ground = onFill ? this.theme.text : this.theme.background;
    const kept = Math.min(contrast(original, reference), TEXT_CONTRAST);
    return this.legible(mapped, kept, ground);
  }

  legible(ink, minimum, ground = this.theme.background) {
    if (contrast(ink.withAlpha(1), ground) >= minimum) {
      return ink;
    }
    const toward = ground.lightness < 0.6 ? 1 : -1;
    let lab = ink.lab;
    for (let step = 0; step < LEGIBILITY_STEPS; step++) {
      lab = [clamp(lab[0] + toward * 0.02, 0, 1), lab[1] * 0.97, lab[2] * 0.97];
      if (contrast(ink.withLab(lab).withAlpha(1), ground) >= minimum) {
        break;
      }
    }
    return ink.withLab(lab);
  }
}
