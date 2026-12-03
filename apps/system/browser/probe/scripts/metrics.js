(theme => {
  const SAMPLES = 2000;
  const REPORTED = 12;
  const LARGE_SHARE = 0.01;
  const GLARE_STEP = 0.35;
  const channels = text => {
    const hex = /^#([0-9a-f]{6})$/i.exec(text);
    if (hex) {
      const value = parseInt(hex[1], 16);
      return { r: value >> 16, g: (value >> 8) & 255, b: value & 255, a: 1 };
    }
    const match = /rgba?\(([^)]+)\)/.exec(text);
    if (!match) {
      return null;
    }
    const parts = match[1].split(/[\s,/]+/).filter(Boolean).map(Number);
    return { r: parts[0], g: parts[1], b: parts[2], a: parts.length > 3 ? parts[3] : 1 };
  };
  const linear = value => {
    const channel = value / 255;
    return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
  };
  const luminance = color => 0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b);
  const ratio = (first, second) => {
    const a = luminance(first);
    const b = luminance(second);
    return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  };
  const over = (top, bottom) => ({
    r: top.r * top.a + bottom.r * (1 - top.a),
    g: top.g * top.a + bottom.g * (1 - top.a),
    b: top.b * top.a + bottom.b * (1 - top.a),
    a: 1,
  });
  const canvas = channels(getComputedStyle(document.documentElement).backgroundColor);
  const fallback = canvas && canvas.a > 0 ? canvas : channels(theme.background);
  const ground = element => {
    const layers = [];
    for (let node = element; node && node.nodeType === 1; node = node.parentElement ?? node.getRootNode()?.host) {
      const color = channels(getComputedStyle(node).backgroundColor);
      if (color && color.a > 0) {
        layers.push(color);
        if (color.a >= 1) {
          break;
        }
      }
    }
    return layers.reverse().reduce((bottom, top) => over(top, bottom), fallback);
  };
  const path = element => {
    const parts = [];
    for (let node = element; node && node.nodeType === 1 && parts.length < 4; node = node.parentElement) {
      const id = node.id ? `#${node.id}` : "";
      const name = typeof node.className === "string" && node.className.trim() ? `.${node.className.trim().split(/\s+/).slice(0, 2).join(".")}` : "";
      parts.unshift(`${node.localName}${id}${name}`);
    }
    return parts.join(" > ");
  };
  const shown = element => {
    const box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && box.bottom > 0 && box.top < innerHeight && box.right > 0 && box.left < innerWidth;
  };
  const texts = new Set();
  const walker = document.createTreeWalker(document.body ?? document.documentElement, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node && texts.size < SAMPLES; node = walker.nextNode()) {
    if (node.data.trim() && node.parentElement) {
      texts.add(node.parentElement);
    }
  }
  const low = [];
  let checked = 0;
  for (const element of texts) {
    const style = getComputedStyle(element);
    if (!shown(element) || style.visibility === "hidden" || Number(style.opacity) === 0) {
      continue;
    }
    const ink = channels(style.color);
    if (!ink) {
      continue;
    }
    checked += 1;
    const back = ground(element);
    const contrast = ratio(over(ink, back), back);
    if (contrast < 3) {
      low.push({ at: path(element), color: style.color, ground: `rgb(${back.r | 0}, ${back.g | 0}, ${back.b | 0})`, contrast: Math.round(contrast * 100) / 100 });
    }
  }
  const viewport = innerWidth * innerHeight;
  const themeGround = luminance(channels(theme.background));
  const glare = [];
  for (const element of document.querySelectorAll("body *")) {
    const color = channels(getComputedStyle(element).backgroundColor);
    if (!color || color.a < 0.9 || !shown(element)) {
      continue;
    }
    const box = element.getBoundingClientRect();
    if ((box.width * box.height) / viewport < LARGE_SHARE) {
      continue;
    }
    if (Math.abs(Math.sqrt(luminance(color)) - Math.sqrt(themeGround)) > GLARE_STEP) {
      glare.push({ at: path(element), color: getComputedStyle(element).backgroundColor, share: Math.round(((box.width * box.height) / viewport) * 100) / 100 });
    }
  }
  return {
    title: document.title,
    texts: checked,
    lowContrast: low.length,
    lowContrastSamples: low.slice(0, REPORTED),
    glare: glare.length,
    glareSamples: glare.sort((a, b) => b.share - a.share).slice(0, REPORTED),
  };
})
