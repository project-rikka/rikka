const STYLED_SCHEMES = new Set(["http:", "https:", "file:"]);
const BLANK_PAGES = new Set(["about:blank", "about:srcdoc"]);
const DOCUMENT_TYPES = new Set(["text/html", "application/xhtml+xml", "image/svg+xml", "text/plain"]);
const OPAQUE_CANVAS = 0.5;
const GRID = [0.2, 0.5, 0.8];
const GRID_QUORUM = 5;
const PLAUSIBLE_INK = 3;
const CALM = "*, *::before, *::after { transition: none !important; }";

class Restyle {
  constructor(host) {
    this.host = host;
    this.window = host.window;
    this.document = host.document;
    this.options = host.options;
    this.active = false;
    this.final = false;
    this.intercepted = false;
    this.defaultsSheet = null;
    this.generation = 0;
    colorParser = text => host.inspector.colorToRGBA(text);
  }

  begin() {
    if (this.#eligible()) {
      this.#activate();
    }
  }

  update(options) {
    const sameLook = lookOf(options) === lookOf(this.options);
    this.options = options;
    if (sameLook && this.active === this.#eligible()) {
      return;
    }
    this.#deactivate();
    this.begin();
  }

  stop() {
    this.#deactivate();
  }

  sheetChanged(sheet, applicable) {
    if (!this.active || !applicable) {
      return;
    }
    this.#calm();
    const root = sheet.ownerNode?.getRootNode();
    if (root && root !== this.document && root.host) {
      this.elements.adopt(root);
    }
    this.elements.quietly(() => {
      if (!this.sheets.process(sheet) && !sheet.ownerNode) {
        this.sheets.reprocess(sheet);
      }
      this.#settle();
    });
  }

  sheetRemoved(sheet) {
    if (this.active) {
      this.sheets.forget(sheet);
    }
  }

  #eligible() {
    const options = this.options;
    if (!options) {
      return false;
    }
    const exceptions = options.exceptions ?? [];
    const site = this.host.topSite;
    if (site && exceptions.some(excepted => site === excepted || site.endsWith(`.${excepted}`))) {
      return false;
    }
    if (!DOCUMENT_TYPES.has(this.document.contentType)) {
      return false;
    }
    const location = this.document.location;
    return Boolean(location) && (STYLED_SCHEMES.has(location.protocol) || BLANK_PAGES.has(location.href));
  }

  #activate() {
    const theme = new Theme(this.options);
    const context = {
      theme,
      ledger: new Ledger(),
      variables: new Variables(),
      signals: new Signals(),
      className: this.host.className,
      bases: new WeakMap(),
      baseOf: style => context.bases.get(style) ?? this.document.baseURI,
      write: work => this.elements.quietly(work),
      original: (element, property) => this.#original(element, property),
      settle: () => this.#settle(),
    };
    context.declarations = new Declarations(context);
    this.context = context;
    this.sheets = new Stylesheets(context);
    this.elements = new Elements(context, this.window, this.document);
    this.active = true;
    this.final = false;
    this.#calm();
    this.#intercept();
    this.#adopt(this.#page());
    this.#processAll();
    this.elements.start();
    this.#reconsider();
    const generation = ++this.generation;
    const current = work => () => {
      if (this.active && generation === this.generation) {
        work();
      }
    };
    if (this.document.readyState === "loading") {
      this.window.addEventListener("DOMContentLoaded", current(() => this.#finish()), { once: true });
    } else {
      this.#finish();
    }
    if (this.document.readyState !== "complete") {
      this.window.addEventListener("load", current(() => this.#loaded()), { once: true });
    }
  }

  #voteThemeColor() {
    const content = this.document.querySelector('meta[name="theme-color"]')?.content?.trim() ?? "";
    const themeColor = parseColor(content);
    if (themeColor) {
      this.context.signals.vote(themeColor, 1);
    }
  }

  #loaded() {
    this.context.glyphs.revisit();
    this.elements.quietly(() => this.elements.audit(this.document.body));
    this.#settle();
  }

  #deactivate() {
    if (!this.active) {
      return;
    }
    this.active = false;
    this.elements.restore();
    this.elements.stop();
    this.context.ledger.restoreAll();
    this.context.glyphs.close();
    this.defaultsSheet?.remove();
    this.defaultsSheet = null;
    this.calming?.remove();
    this.calming = null;
  }

  #adopt(page) {
    const context = this.context;
    this.page = page;
    context.glyphs?.close();
    context.mapper = new Mapper(context.theme, page);
    context.rewriter = new Rewriter(context.mapper, context.variables);
    context.logoRewriter = new Rewriter(context.mapper.keepingHues(), context.variables);
    context.glyphs = new Glyphs(context, this.window, this.document);
    this.#defaults();
  }

  #defaults() {
    this.defaultsSheet?.remove();
    const scheme = this.context.theme.dark ? "dark" : "light";
    this.defaultsSheet = this.host.addSheet(`:root { color-scheme: ${scheme} !important; }`, "user");
  }

  #processAll() {
    for (const sheet of this.host.inspector.getAllStyleSheets(this.document, true)) {
      this.sheets.process(sheet);
    }
    this.context.declarations.settleVariables();
  }

  #settle() {
    this.context.declarations.settleVariables();
    if (this.reconsidering) {
      return;
    }
    this.reconsidering = true;
    Promise.resolve().then(() => {
      this.reconsidering = false;
      if (this.active) {
        this.#reconsider();
      }
    });
  }

  #reconsider() {
    const page = this.#page(this.final);
    if (this.#turned(page)) {
      this.#remap(page);
    }
  }

  #turned(page) {
    return page.dark !== this.page.dark || page.adaptive !== this.page.adaptive;
  }

  #finish() {
    if (!this.active) {
      return;
    }
    this.final = true;
    this.elements.watchBody();
    this.#voteThemeColor();
    const page = this.#page(true);
    if (!page.sameAs(this.page)) {
      this.#remap(page);
    }
    this.context.glyphs.revisit();
    this.elements.settleLoaded();
  }

  #calm() {
    if (this.calming) {
      return;
    }
    this.calming = this.host.addSheet(CALM, "user");
    const window = this.window;
    window.requestAnimationFrame(() =>
      window.requestAnimationFrame(() => {
        this.calming?.remove();
        this.calming = null;
      })
    );
  }

  #remap(page, rechecked = false) {
    this.#calm();
    const context = this.context;
    this.elements.restore();
    context.ledger.restoreAll();
    context.variables = new Variables();
    context.signals = new Signals();
    context.signals.adaptive = page.adaptive;
    if (this.final) {
      this.#voteThemeColor();
    }
    this.sheets.clear();
    this.#adopt(page);
    this.elements.quietly(() => this.#processAll());
    const settled = this.#page(this.final);
    if (!rechecked && this.#turned(settled)) {
      this.#remap(settled, true);
      return;
    }
    this.elements.restyleAll();
  }

  #page(measure = false) {
    const document = this.document;
    const wanted = this.context.theme.dark ? "dark" : "light";
    const declared = document.querySelector('meta[name="color-scheme"]')?.content ?? "";
    const adaptive = this.context.signals.adaptive || declared.toLowerCase().includes(wanted);
    const roots = [document.body, document.documentElement].filter(Boolean);
    const canvas =
      roots
        .map(element => this.#original(element, "background-color"))
        .find(ink => ink && ink.alpha >= OPAQUE_CANVAS) ?? (measure ? this.#measuredCanvas() : null);
    const ink = roots.map(element => this.#original(element, "color")).find(Boolean);
    const theme = this.context.theme;
    const plain = adaptive ? new Page({ canvas: theme.background, ink: theme.text }) : Page.plain();
    const ground = canvas?.withAlpha(1) ?? plain.canvas;
    const darkGround = ground.lightness < 0.6;
    const opposite = parseColor(darkGround ? "#ffffff" : "#000000");
    const plausible =
      ink &&
      contrast(ink.withAlpha(1), ground) >= PLAUSIBLE_INK &&
      (darkGround ? ink.lightness > ground.lightness : ink.lightness < ground.lightness);
    return new Page({
      canvas: ground,
      ink: plausible ? ink.withAlpha(1) : canvas ? opposite : plain.ink,
      adaptive,
      accent: this.context.signals.accent(),
    });
  }

  #measuredCanvas() {
    const width = this.window.innerWidth;
    const height = this.window.innerHeight;
    if (!width || !height || !this.document.body) {
      return null;
    }
    const found = [];
    for (const across of GRID) {
      for (const down of GRID) {
        for (const element of this.document.elementsFromPoint(across * width, down * height)) {
          const ink = this.#original(element, "background-color");
          if (ink && ink.alpha >= OPAQUE_CANVAS) {
            found.push(ink);
            break;
          }
        }
      }
    }
    if (found.length < GRID_QUORUM) {
      return null;
    }
    const dark = found.filter(ink => ink.lightness < 0.6).length * 2 > found.length;
    const side = found.filter(ink => ink.lightness < 0.6 === dark).sort((a, b) => a.lightness - b.lightness);
    return side[Math.floor(side.length / 2)];
  }

  #original(element, property) {
    const styles = [];
    for (const rule of this.host.inspector.getMatchingCSSRules(element)) {
      if (rule.style) {
        styles.push(rule.style);
      }
    }
    styles.push(element.style);
    let found = null;
    let important = false;
    for (const style of styles) {
      const original = this.#declared(style, property);
      if (!original?.value || (important && !original.priority)) {
        continue;
      }
      const ink = parseColor(this.#resolved(element, original.value.trim()) || "") ?? this.#fromShorthand(element, original);
      if (ink) {
        found = ink;
        important = Boolean(original.priority);
      }
    }
    return found;
  }

  #declared(style, property) {
    const { ledger } = this.context;
    const longhand = ledger.original(style, property);
    if (longhand?.value || property !== "background-color") {
      return longhand;
    }
    const shorthand = ledger.original(style, "background");
    return shorthand?.value ? { ...shorthand, shorthand: true } : longhand;
  }

  #fromShorthand(element, original) {
    if (!original.shorthand) {
      return null;
    }
    this.scratch ??= this.document.createElement("div");
    this.scratch.style.background = this.#resolved(element, original.value.trim());
    return parseColor(this.scratch.style.backgroundColor);
  }

  #resolved(element, value) {
    const substitutedValue = value.includes("var(") ? substituted(value, this.window.getComputedStyle(element)) : value;
    return withArm(substitutedValue, this.context.theme.dark);
  }

  #intercept() {
    if (this.intercepted) {
      return;
    }
    this.intercepted = true;
    const program = this;
    const waived = this.host.waive(this.window);
    const wrap = (prototype, name, after) => {
      if (typeof prototype?.[name] !== "function") {
        return;
      }
      const window = this.window;
      this.host.exportFunction(
        function (...parameters) {
          let result;
          try {
            result = this[name](...parameters);
          } catch (error) {
            throw new window.DOMException(String(error?.message ?? error), String(error?.name ?? "Error"));
          }
          if (program.active) {
            try {
              after(this, result, parameters);
            } catch (error) {
              console.error(error);
            }
          }
          return result;
        },
        prototype,
        { defineAs: name }
      );
    };
    wrap(waived.CSSStyleSheet?.prototype, "insertRule", (sheet, at) => this.#inserted(sheet, sheet.cssRules[at]));
    wrap(waived.CSSStyleSheet?.prototype, "addRule", sheet => this.#inserted(sheet, sheet.cssRules[sheet.cssRules.length - 1]));
    wrap(waived.CSSGroupingRule?.prototype, "insertRule", (group, at) => this.#inserted(group.parentStyleSheet, group.cssRules[at]));
    wrap(waived.CSSStyleSheet?.prototype, "replaceSync", sheet => this.#replaced(sheet));
  }

  #inserted(sheet, rule) {
    if (!sheet || !rule) {
      return;
    }
    this.elements.quietly(() => {
      if (!this.sheets.process(sheet)) {
        this.sheets.processRule(sheet, rule);
      }
      this.#settle();
    });
  }

  #replaced(sheet) {
    this.elements.quietly(() => {
      this.sheets.reprocess(sheet);
      this.#settle();
    });
  }
}

function withArm(text, dark) {
  let output = "";
  let at = 0;
  const lower = text.toLowerCase();
  while (at < text.length) {
    const start = lower.indexOf("light-dark(", at);
    if (start < 0) {
      return output + text.slice(at);
    }
    const close = closingParenthesis(text, start + 10);
    const [light, ...darkArm] = splitTopLevel(text.slice(start + 11, close), ",");
    output += text.slice(at, start) + withArm((dark ? darkArm.join(",") : light).trim(), dark);
    at = close + 1;
  }
  return output;
}

function substituted(text, computed) {
  let output = "";
  let at = 0;
  while (at < text.length) {
    const start = text.indexOf("var(", at);
    if (start < 0) {
      return output + text.slice(at);
    }
    const close = closingParenthesis(text, start + 3);
    const [head, ...fallback] = splitTopLevel(text.slice(start + 4, close), ",");
    const value = computed.getPropertyValue(head.trim()).trim();
    output += text.slice(at, start) + (value || substituted(fallback.join(",").trim(), computed));
    at = close + 1;
  }
  return output;
}

function lookOf(options) {
  return JSON.stringify({ ...options, exceptions: null });
}

function start(host) {
  const restyle = new Restyle(host);
  const guarded = work => {
    try {
      work();
    } catch (error) {
      console.error(error);
    }
  };
  guarded(() => restyle.begin());
  return {
    sheetChanged: (sheet, applicable) => guarded(() => restyle.sheetChanged(sheet, applicable)),
    sheetRemoved: sheet => guarded(() => restyle.sheetRemoved(sheet)),
    update: options => guarded(() => restyle.update(options)),
    stop: () => guarded(() => restyle.stop()),
  };
}
