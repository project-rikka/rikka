const PRESENTATION = [
  { attribute: "bgcolor", property: "background-color", role: Role.Background, on: null },
  { attribute: "color", property: "color", role: Role.Text, on: "font" },
  { attribute: "text", property: "color", role: Role.Text, on: "body" },
  { attribute: "fill", property: "fill", role: Role.Text, on: null },
  { attribute: "stroke", property: "stroke", role: Role.Text, on: null },
  { attribute: "stop-color", property: "stop-color", role: Role.Background, on: null },
  { attribute: "flood-color", property: "flood-color", role: Role.Background, on: null },
];
const WATCHED_ATTRIBUTES = ["style", ...PRESENTATION.map(entry => entry.attribute)];
const ILLUSTRATION_ROLES = new Map([
  ...PROPERTY_ROLES,
  ["fill", Role.Background],
  ["stroke", Role.Border],
]);
const ICON_EXTENT = 48;
const GLYPH_EXTENT = 512;
const THEME_ATTRIBUTES = ["class", "data-theme", "data-color-mode", "data-color-scheme", "theme", "dark"];
const INVERTED = "invert(1) hue-rotate(180deg)";
const EDGE_TOLERANCE = 6;
const PRUNE_FLOOR = 1024;
const CANVAS_MATCH = 1.04;
const RECTANGLE_EDGE = 0.85;
const MAT_MINIMUM = 32 * 32;
const MAT_DEPTH = 4;
const MAT_REACH = 1.6;
const BACKDROP_SHARE = 0.3;
const BACKDROP_HEIGHT = 120;
const BACKDROPS = 24;
const OVERLAID_TEXTS = 200;
const OVERLAP = 0.5;
const BACKDROP_CONTRAST = 3;
const AUDIT_TEXTS = 1500;
const AUDIT_MINIMUM = 3;
const AUDIT_MARGIN = 0.5;
const OPAQUE_GROUND = 0.9;
const MEDIA = new Set(["img", "video", "picture"]);
const PLAIN_DRAWING = Object.freeze({ roles: PROPERTY_ROLES, logo: false });
const LOGO_CONTEXT = '[id*="logo" i], [class*="logo" i], [aria-label*="logo" i], [id*="brand" i], [class*="brand" i]';
const SHOWN_ELEMENT = 1;

class Elements {
  constructor(context, window, document) {
    this.context = context;
    this.window = window;
    this.document = document;
    this.roots = new Set();
    this.styled = new Set();
    this.pruneAt = PRUNE_FLOOR;
    this.waiting = new WeakSet();
    this.drawings = new WeakMap();
    this.closed = false;
    this.observer = new window.MutationObserver(records => this.#records(records));
    this.themes = new window.MutationObserver(() => this.context.settle());
  }

  start() {
    this.#observe(this.document);
    this.themes.observe(this.document.documentElement, { attributes: true, attributeFilter: THEME_ATTRIBUTES });
    this.quietly(() => this.#scan(this.document));
    this.watchBody();
  }

  watchBody() {
    if (this.document.body) {
      this.themes.observe(this.document.body, { attributes: true, attributeFilter: THEME_ATTRIBUTES });
    }
  }

  stop() {
    this.closed = true;
    this.observer.disconnect();
    this.themes.disconnect();
    this.roots.clear();
  }

  restyleAll() {
    const roots = [...this.roots];
    this.styled.clear();
    this.drawings = new WeakMap();
    this.quietly(() => {
      for (const root of roots) {
        this.#scan(root);
      }
    });
  }

  quietly(work) {
    this.#records(this.observer.takeRecords());
    try {
      work();
    } finally {
      this.observer.takeRecords();
    }
  }

  restore() {
    this.quietly(() => {
      for (const element of this.styled) {
        this.context.ledger.restore(element.style);
      }
    });
    this.styled.clear();
  }

  adopt(root) {
    if (root && !this.roots.has(root)) {
      this.#observe(root);
      this.quietly(() => this.#scan(root));
    }
  }

  #observe(root) {
    this.roots.add(root);
    this.observer.observe(root, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeFilter: WATCHED_ATTRIBUTES,
    });
  }

  #records(records) {
    if (!records.length) {
      return;
    }
    const changed = new Set();
    const added = [];
    for (const record of records) {
      if (record.type === "childList") {
        for (const node of record.addedNodes) {
          if (node.nodeType === SHOWN_ELEMENT) {
            added.push(node);
          }
        }
      } else if (record.type === "attributes") {
        changed.add(record.target);
      }
    }
    if (!changed.size && !added.length) {
      return;
    }
    try {
      this.observer.takeRecords();
      for (const element of changed) {
        this.context.ledger.adoptChanges(element.style);
        this.#restyle(element);
      }
      for (const node of added) {
        this.#scan(node);
        if (this.loaded) {
          this.audit(node);
        }
      }
      this.context.declarations.settleVariables();
      this.#prune();
    } finally {
      this.observer.takeRecords();
    }
  }

  #prune() {
    if (this.styled.size < this.pruneAt) {
      return;
    }
    const { ledger, variables } = this.context;
    for (const element of this.styled) {
      if (!element.isConnected) {
        this.styled.delete(element);
        ledger.forget(element.style);
        variables.undefine(element.style);
      }
    }
    this.pruneAt = Math.max(PRUNE_FLOOR, this.styled.size * 2);
  }

  #scan(root) {
    const walker = this.document.createTreeWalker(root, this.window.NodeFilter.SHOW_ELEMENT);
    let element = root.nodeType === SHOWN_ELEMENT ? root : walker.nextNode();
    while (element) {
      this.#restyle(element);
      const shadow = element.openOrClosedShadowRoot;
      if (shadow && !this.roots.has(shadow)) {
        this.#observe(shadow);
        this.#scan(shadow);
      }
      element = walker.nextNode();
    }
  }

  #restyle(element) {
    if (element.localName === "img") {
      this.#picture(element);
    }
    const presented = PRESENTATION.filter(
      entry => (!entry.on || element.localName === entry.on) && element.hasAttribute(entry.attribute)
    );
    if (!presented.length && !element.hasAttribute("style")) {
      return;
    }
    const style = element.style;
    if (!style) {
      return;
    }
    const { roles, logo } = this.#drawing(element);
    const rewriter = logo ? this.context.logoRewriter : this.context.rewriter;
    if (element.hasAttribute("style")) {
      this.styled.add(element);
      this.context.declarations.visit(style, null, roles, rewriter);
    }
    for (const entry of presented) {
      const original = this.context.ledger.original(style, entry.property);
      if (original?.value) {
        continue;
      }
      const value = element.getAttribute(entry.attribute).trim();
      const role = roles.get(entry.property) ?? entry.role;
      const rewritten = rewriter.rewrite(value, role);
      if (rewritten !== value) {
        this.styled.add(element);
        this.context.ledger.write(style, entry.property, rewritten, "");
      }
    }
  }

  #drawing(element) {
    const svg = element.localName === "svg" ? element : element.ownerSVGElement;
    if (!svg) {
      return PLAIN_DRAWING;
    }
    let drawing = this.drawings.get(svg);
    if (!drawing) {
      const box = svg.getBoundingClientRect();
      drawing = {
        roles: Math.min(box.width, box.height) > ICON_EXTENT ? ILLUSTRATION_ROLES : PROPERTY_ROLES,
        logo: Boolean(svg.closest(LOGO_CONTEXT)),
      };
      this.drawings.set(svg, drawing);
    }
    return drawing;
  }

  #picture(image) {
    if (!image.complete || !image.naturalWidth) {
      if (!this.waiting.has(image)) {
        this.waiting.add(image);
        image.addEventListener(
          "load",
          () => {
            if (!this.closed) {
              this.quietly(() => this.#picture(image));
            }
          },
          { once: true }
        );
      }
      return;
    }
    const sample = sampleImage(this.document, image);
    if (!sample) {
      return;
    }
    const lightInk = this.context.mapper.page.dark;
    const small = Math.max(image.width, image.height) <= GLYPH_EXTENT;
    if (this.context.mapper.invert && small && glyphStats(sample.pixels, lightInk)) {
      this.#dress(image, "filter", INVERTED);
      return;
    }
    const frame = margins(sample, this.context.mapper.page.canvas);
    if (frame && !this.#canvasMatches()) {
      this.#dress(image, "clip-path", frame);
    }
  }

  #canvasMatches() {
    const { mapper, theme } = this.context;
    return contrast(mapper.page.canvas, theme.background) < CANVAS_MATCH;
  }

  #dress(image, property, value) {
    const original = this.context.ledger.original(image.style, property);
    if (original?.value) {
      return;
    }
    this.styled.add(image);
    this.context.ledger.write(image.style, property, value, "important");
  }

  settleLoaded() {
    this.loaded = true;
    this.quietly(() => {
      this.audit(this.document.body);
      for (const canvas of this.document.querySelectorAll("canvas")) {
        this.#mat(canvas);
      }
      if (this.context.mapper.invert) {
        for (const backdrop of this.#backdrops()) {
          this.#overlaid(backdrop);
        }
      }
    });
  }

  audit(root) {
    if (!root || this.closed) {
      return;
    }
    const walker = this.document.createTreeWalker(root, this.window.NodeFilter.SHOW_TEXT);
    const texts = new Set();
    for (let node = walker.nextNode(); node && texts.size < AUDIT_TEXTS; node = walker.nextNode()) {
      if (node.data.trim() && node.parentElement) {
        texts.add(node.parentElement);
      }
    }
    const { theme, mapper } = this.context;
    for (const text of texts) {
      const shown = parseColor(this.window.getComputedStyle(text).color);
      if (!shown || shown.alpha < 0.5) {
        continue;
      }
      const groundElement = this.#groundOf(text);
      const ground = groundElement
        ? parseColor(this.window.getComputedStyle(groundElement).backgroundColor)?.withAlpha(1)
        : theme.background;
      if (!ground) {
        continue;
      }
      const current = contrast(shown.withAlpha(1), ground);
      if (current >= AUDIT_MINIMUM) {
        continue;
      }
      const originalText = this.#inheritedOriginal(text, null);
      const originalGround = groundElement ? this.context.original(groundElement, "background-color") : mapper.page.canvas;
      if (!originalText || !originalGround) {
        continue;
      }
      if (contrast(originalText.withAlpha(1), originalGround.withAlpha(1)) < current + AUDIT_MARGIN) {
        continue;
      }
      const better = [theme.text, theme.background].reduce((best, ink) =>
        contrast(ink, ground) > contrast(best, ground) ? ink : best
      );
      if (contrast(better, ground) > current) {
        this.#dress(text, "color", better.css());
      }
    }
  }

  #groundOf(element) {
    for (let node = element; node && node.nodeType === SHOWN_ELEMENT; node = node.parentElement) {
      const style = this.window.getComputedStyle(node);
      if (style.backgroundImage !== "none") {
        return null;
      }
      const color = parseColor(style.backgroundColor);
      if (color && color.alpha >= OPAQUE_GROUND) {
        return node;
      }
    }
    return null;
  }

  #mat(canvas) {
    const box = canvas.getBoundingClientRect();
    const area = box.width * box.height;
    if (area < MAT_MINIMUM) {
      return;
    }
    let element = canvas.parentElement;
    for (let depth = 0; element && depth < MAT_DEPTH; depth++, element = element.parentElement) {
      const around = element.getBoundingClientRect();
      if (around.width * around.height > area * MAT_REACH) {
        return;
      }
      const original = this.context.original(element, "background-color");
      if (original && original.alpha >= 0.5) {
        this.#dress(element, "background-color", original.css());
        return;
      }
    }
  }

  #backdrops() {
    const window = this.window;
    const wide = window.innerWidth * BACKDROP_SHARE;
    const found = [];
    for (const element of this.document.querySelectorAll("img, video, picture, [style*='url('], section, header, div")) {
      if (found.length >= BACKDROPS) {
        break;
      }
      const box = element.getBoundingClientRect();
      if (box.width < wide || box.height < BACKDROP_HEIGHT) {
        continue;
      }
      if (MEDIA.has(element.localName)) {
        const image = element.localName === "picture" ? element.querySelector("img") : element;
        if (image?.localName === "img") {
          found.push({ element: element.parentElement, box, source: Promise.resolve(image) });
        }
        continue;
      }
      const address = firstAddress(window.getComputedStyle(element).backgroundImage);
      if (address) {
        found.push({ element, box, source: loadImage(window, address) });
      }
    }
    return found;
  }

  #average(image) {
    if (!image?.naturalWidth) {
      return null;
    }
    const sample = sampleImage(this.document, image);
    if (!sample) {
      return null;
    }
    const sum = [0, 0, 0];
    let counted = 0;
    for (let at = 0; at < sample.pixels.length; at += 4) {
      if (sample.pixels[at + 3] > 200) {
        sum[0] += sample.pixels[at];
        sum[1] += sample.pixels[at + 1];
        sum[2] += sample.pixels[at + 2];
        counted += 1;
      }
    }
    if (counted < sample.pixels.length / 8) {
      return null;
    }
    return parseColor(`rgb(${sum.map(channel => Math.round(channel / counted)).join(" ")})`);
  }

  #overlaid({ element, box, source }) {
    if (!element) {
      return;
    }
    source.then(image => {
      if (this.closed) {
        return;
      }
      const ground = this.#average(image);
      if (ground && this.context.mapper.invert) {
        this.quietly(() => this.#keepLegibleOver(element, box, ground));
      }
    });
  }

  #keepLegibleOver(element, box, ground) {
    const walker = this.document.createTreeWalker(element, this.window.NodeFilter.SHOW_TEXT);
    const texts = new Set();
    for (let node = walker.nextNode(); node && texts.size < OVERLAID_TEXTS; node = walker.nextNode()) {
      if (node.data.trim() && node.parentElement) {
        texts.add(node.parentElement);
      }
    }
    for (const text of texts) {
      const own = text.getBoundingClientRect();
      const width = Math.min(own.right, box.right) - Math.max(own.left, box.left);
      const height = Math.min(own.bottom, box.bottom) - Math.max(own.top, box.top);
      if (width <= 0 || height <= 0 || width * height < own.width * own.height * OVERLAP) {
        continue;
      }
      const original = this.#inheritedOriginal(text, element);
      const shown = parseColor(this.window.getComputedStyle(text).color);
      if (!original || !shown) {
        continue;
      }
      const kept = contrast(original.withAlpha(1), ground);
      if (kept >= BACKDROP_CONTRAST && kept > contrast(shown.withAlpha(1), ground) + 1) {
        this.#dress(text, "color", original.css());
      }
    }
  }

  #inheritedOriginal(element, limit) {
    for (let node = element; node; node = node.parentElement) {
      const original = this.context.original(node, "color");
      if (original) {
        return original;
      }
      if (node === limit) {
        return null;
      }
    }
    return null;
  }
}

function margins({ width, height, pixels }, canvas) {
  const at = (x, y) => (y * width + x) * 4;
  const close = (offset, [r, g, b]) =>
    pixels[offset + 3] === 255 &&
    Math.abs(pixels[offset] - r) <= EDGE_TOLERANCE &&
    Math.abs(pixels[offset + 1] - g) <= EDGE_TOLERANCE &&
    Math.abs(pixels[offset + 2] - b) <= EDGE_TOLERANCE;
  const edge = canvas.rgb();
  const row = (y, color) => {
    for (let x = 0; x < width; x++) {
      if (!close(at(x, y), color)) {
        return false;
      }
    }
    return true;
  };
  const column = (x, color) => {
    for (let y = 0; y < height; y++) {
      if (!close(at(x, y), color)) {
        return false;
      }
    }
    return true;
  };
  if (!row(0, edge) || !row(height - 1, edge) || !column(0, edge) || !column(width - 1, edge)) {
    return null;
  }
  let top = 0;
  while (top < height && row(top, edge)) {
    top += 1;
  }
  let bottom = 0;
  while (bottom < height - top && row(height - 1 - bottom, edge)) {
    bottom += 1;
  }
  let left = 0;
  while (left < width && column(left, edge)) {
    left += 1;
  }
  let right = 0;
  while (right < width - left && column(width - 1 - right, edge)) {
    right += 1;
  }
  if (top + bottom >= height || left + right >= width) {
    return null;
  }
  const covered = (count, at) => {
    let differing = 0;
    for (let step = 0; step < count; step++) {
      if (!close(at(step), edge)) {
        differing += 1;
      }
    }
    return differing / count >= RECTANGLE_EDGE;
  };
  const straight =
    covered(width, x => at(x, top)) &&
    covered(width, x => at(x, height - 1 - bottom)) &&
    covered(height, y => at(left, y)) &&
    covered(height, y => at(width - 1 - right, y));
  if (!straight) {
    return null;
  }
  const percent = (value, total) => `${Math.round((value / total) * 1000) / 10}%`;
  return `inset(${percent(top, height)} ${percent(right, width)} ${percent(bottom, height)} ${percent(left, width)})`;
}
