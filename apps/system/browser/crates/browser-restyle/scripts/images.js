const GLYPH_PROPERTIES = new Set(["background-image", "list-style-image", "border-image-source", "content"]);
const GLYPH_PIXELS = 512 * 512;
const URL_PATTERN = String.raw`url\(\s*(['"]?)([^'")]+)\1\s*\)`;
const URL_TOKEN = new RegExp(URL_PATTERN, "g");
const TRANSPARENT_SHARE = 0.2;
const DARK_SHARE = 0.75;
const INKED_SHARE = 0.45;
const DARK_LUMINANCE = 0.45;
const GRAY_SPREAD = 40;
const SAMPLE_LIMIT = 128;
const TEXTURE_SPREAD = 24;
const TEXTURE_EDGE = 0.25;
const TEXTURE_DEVIATION = 0.06;
const UNRENDERED_KEPT = 2048;
const STATELESS = /::?(?:before|after|marker|placeholder|backdrop|selection|first-line|first-letter|file-selector-button|hover|active|focus|focus-visible|focus-within|visited|target|-(?:webkit|moz)-[\w-]+)(?:\([^)]*\))?/gi;

function firstAddress(value) {
  return new RegExp(URL_PATTERN).exec(value)?.[2] ?? null;
}

function pixelLuminance(pixels, at) {
  return (0.2126 * pixels[at] + 0.7152 * pixels[at + 1] + 0.0722 * pixels[at + 2]) / 255;
}

function loadImage(window, address) {
  return new Promise(resolve => {
    const image = new window.Image();
    image.addEventListener("load", () => resolve(image), { once: true });
    image.addEventListener("error", () => resolve(null), { once: true });
    image.src = address;
  });
}

function paint(document, image, width, height) {
  const canvas = document.createElement("canvas");
  canvas.width = width;
  canvas.height = height;
  const drawing = canvas.getContext("2d");
  drawing.drawImage(image, 0, 0, width, height);
  return { canvas, drawing, picture: drawing.getImageData(0, 0, width, height) };
}

function sampleImage(document, image) {
  try {
    const scale = Math.min(1, SAMPLE_LIMIT / Math.max(image.naturalWidth, image.naturalHeight));
    const width = Math.max(1, Math.round(image.naturalWidth * scale));
    const height = Math.max(1, Math.round(image.naturalHeight * scale));
    return { width, height, pixels: paint(document, image, width, height).picture.data };
  } catch (error) {
    console.debug(`restyle could not sample an image: ${error}`);
    return null;
  }
}

function rendered(document, selector) {
  if (!selector) {
    return true;
  }
  try {
    return Boolean(document.querySelector(selector.replace(STATELESS, "") || "*"));
  } catch {
    return true;
  }
}

function glyphStats(pixels, lightInk) {
  let clear = 0;
  let painted = 0;
  let inked = 0;
  let colored = 0;
  for (let at = 0; at < pixels.length; at += 4) {
    const alpha = pixels[at + 3] / 255;
    if (alpha < 0.125) {
      clear += 1;
      continue;
    }
    painted += alpha;
    const [r, g, b] = [pixels[at], pixels[at + 1], pixels[at + 2]];
    if (Math.max(r, g, b) - Math.min(r, g, b) >= GRAY_SPREAD) {
      colored += alpha;
      continue;
    }
    const luminance = pixelLuminance(pixels, at);
    if (lightInk ? luminance > 1 - DARK_LUMINANCE : luminance < DARK_LUMINANCE) {
      inked += alpha;
    }
  }
  const total = pixels.length / 4;
  const neutral = painted - colored;
  return (
    painted > 0 &&
    clear / total >= TRANSPARENT_SHARE &&
    neutral > 0 &&
    inked / neutral >= DARK_SHARE &&
    inked / painted >= INKED_SHARE
  );
}

function textureStats(pixels, lightInk) {
  let count = 0;
  let sum = 0;
  let squares = 0;
  for (let at = 0; at < pixels.length; at += 4) {
    const [r, g, b] = [pixels[at], pixels[at + 1], pixels[at + 2]];
    if (pixels[at + 3] < 250 || Math.max(r, g, b) - Math.min(r, g, b) >= TEXTURE_SPREAD) {
      return false;
    }
    const luminance = pixelLuminance(pixels, at);
    sum += luminance;
    squares += luminance * luminance;
    count += 1;
  }
  if (!count) {
    return false;
  }
  const mean = sum / count;
  const deviation = Math.sqrt(Math.max(0, squares / count - mean * mean));
  const canvasSide = lightInk ? mean < TEXTURE_EDGE : mean > 1 - TEXTURE_EDGE;
  return canvasSide && deviation < TEXTURE_DEVIATION;
}

class Glyphs {
  constructor(context, window, document) {
    this.context = context;
    this.window = window;
    this.document = document;
    this.recolored = new Map();
    this.unrendered = [];
    this.closed = false;
  }

  close() {
    this.closed = true;
  }

  watch(style, property, value, base, selector) {
    if (!this.context.mapper.invert || !GLYPH_PROPERTIES.has(property) || !value.includes("url(")) {
      return;
    }
    if (!rendered(this.document, selector)) {
      if (this.unrendered.length < UNRENDERED_KEPT) {
        this.unrendered.push({ style, property, value, base, selector });
      }
      return;
    }
    for (const [, , address] of value.matchAll(URL_TOKEN)) {
      let absolute;
      try {
        absolute = new URL(address, base).href;
      } catch {
        continue;
      }
      this.#recolor(absolute).then(replacement => {
        if (replacement && !this.closed) {
          this.context.write(() => this.#apply(style, property));
        }
      });
    }
  }

  revisit() {
    const waiting = this.unrendered;
    this.unrendered = [];
    for (const { style, property, value, base, selector } of waiting) {
      this.watch(style, property, value, base, selector);
    }
  }

  replaced(value, base) {
    return value.replace(URL_TOKEN, (token, _quote, address) => {
      let absolute;
      try {
        absolute = new URL(address, base).href;
      } catch {
        return token;
      }
      const replacement = this.recolored.get(absolute)?.value;
      return replacement ? `url("${replacement}")` : token;
    });
  }

  #apply(style, property) {
    const { ledger, rewriter } = this.context;
    const original = ledger.original(style, property);
    if (!original?.value) {
      return;
    }
    const base = this.context.baseOf(style);
    const value = this.replaced(rewriter.rewrite(original.value, Role.Background), base);
    if (value !== style.getPropertyValue(property)) {
      ledger.write(style, property, value, original.priority);
    }
  }

  #recolor(address) {
    let entry = this.recolored.get(address);
    if (!entry) {
      entry = { value: null, promise: null };
      entry.promise = loadImage(this.window, address).then(image => {
        entry.value = image && !this.closed ? this.#duotone(image) : null;
        return entry.value;
      });
      this.recolored.set(address, entry);
    }
    return entry.promise;
  }

  #duotone(image) {
    const width = image.naturalWidth;
    const height = image.naturalHeight;
    if (!width || !height || width * height > GLYPH_PIXELS) {
      return null;
    }
    try {
      const { canvas, drawing, picture } = paint(this.document, image, width, height);
      const pixels = picture.data;
      const lightInk = this.context.mapper.page.dark;
      if (!glyphStats(pixels, lightInk) && !textureStats(pixels, lightInk)) {
        return null;
      }
      const ink = this.context.theme.text.rgb();
      const paper = this.context.theme.background.rgb();
      for (let at = 0; at < pixels.length; at += 4) {
        if (pixels[at + 3] === 0) {
          continue;
        }
        const brightness = pixelLuminance(pixels, at);
        const luminance = lightInk ? 1 - brightness : brightness;
        for (let channel = 0; channel < 3; channel++) {
          pixels[at + channel] = Math.round(ink[channel] + (paper[channel] - ink[channel]) * luminance);
        }
      }
      drawing.putImageData(picture, 0, 0);
      return canvas.toDataURL("image/png");
    } catch (error) {
      console.debug(`restyle could not recolour ${image.src}: ${error}`);
      return null;
    }
  }
}
