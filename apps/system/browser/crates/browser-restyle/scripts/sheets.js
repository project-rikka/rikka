const PROPERTY_ROLES = new Map([
  ["background-color", Role.Background],
  ["background-image", Role.Background],
  ["stop-color", Role.Background],
  ["flood-color", Role.Background],
  ["lighting-color", Role.Background],
  ["color", Role.Text],
  ["caret-color", Role.Text],
  ["text-decoration-color", Role.Text],
  ["text-emphasis-color", Role.Text],
  ["-webkit-text-fill-color", Role.Text],
  ["-webkit-text-stroke-color", Role.Text],
  ["fill", Role.Text],
  ["stroke", Role.Text],
  ["accent-color", Role.Text],
  ["border-top-color", Role.Border],
  ["border-right-color", Role.Border],
  ["border-bottom-color", Role.Border],
  ["border-left-color", Role.Border],
  ["border-block-start-color", Role.Border],
  ["border-block-end-color", Role.Border],
  ["border-inline-start-color", Role.Border],
  ["border-inline-end-color", Role.Border],
  ["outline-color", Role.Border],
  ["column-rule-color", Role.Border],
  ["scrollbar-color", Role.Border],
  ["box-shadow", Role.Shadow],
  ["text-shadow", Role.Shadow],
]);

const SHORTHAND_ROLES = new Map([
  ["background", Role.Background],
  ["border", Role.Border],
  ["border-color", Role.Border],
  ["border-top", Role.Border],
  ["border-right", Role.Border],
  ["border-bottom", Role.Border],
  ["border-left", Role.Border],
  ["border-block", Role.Border],
  ["border-inline", Role.Border],
  ["border-block-color", Role.Border],
  ["border-inline-color", Role.Border],
  ["border-block-start", Role.Border],
  ["border-block-end", Role.Border],
  ["border-inline-start", Role.Border],
  ["border-inline-end", Role.Border],
  ["outline", Role.Border],
  ["column-rule", Role.Border],
  ["text-decoration", Role.Text],
  ["text-emphasis", Role.Text],
  ["-webkit-text-stroke", Role.Text],
]);

const COLOR_SCHEME = "color-scheme";
const MASKS = new Set(["mask-image", "-webkit-mask-image", "mask", "-webkit-mask", "mask-mode", "-webkit-mask-box-image"]);
const ACCENT_NAME = /(primary|accent|brand|link|interactive|highlight|focus)/i;
const LINK_SELECTOR = /(^|[\s,>+~(])a([\s,:.[#>+~)]|$)|:link|:any-link|:visited/i;
const BUTTON_SELECTOR = /btn|button|primary|cta|accent|brand/i;
const ROOT_SELECTOR = /^\s*(:root|html)\s*$/i;
const ACCENT_BINS = 24;
const ACCENT_QUORUM = 2.5;
const VARIABLE_ROUNDS = 64;

class Ledger {
  constructor() {
    this.blocks = new Map();
  }

  original(style, property) {
    const entry = this.blocks.get(style)?.get(property);
    if (entry) {
      return entry.kept;
    }
    return { value: style.getPropertyValue(property), priority: style.getPropertyPriority(property) };
  }

  write(style, property, value, priority) {
    let block = this.blocks.get(style);
    if (!block) {
      block = new Map();
      this.blocks.set(style, block);
    }
    let entry = block.get(property);
    if (!entry) {
      entry = { kept: kept(style, property), written: null };
      block.set(property, entry);
    }
    try {
      style.setProperty(property, value, priority);
      entry.written = style.getPropertyValue(property);
    } catch (error) {
      console.debug(`restyle could not write a torn-down declaration: ${error}`);
    }
  }

  adoptChanges(style) {
    const block = this.blocks.get(style);
    if (!block) {
      return;
    }
    for (const [property, entry] of block) {
      if (style.getPropertyValue(property) !== entry.written) {
        entry.kept = kept(style, property);
        entry.written = null;
      }
    }
  }

  restore(style) {
    const block = this.blocks.get(style);
    if (!block) {
      return;
    }
    this.blocks.delete(style);
    try {
      for (const [property, entry] of block) {
        if (entry.kept) {
          style.setProperty(property, entry.kept.value, entry.kept.priority);
        } else {
          style.removeProperty(property);
        }
      }
    } catch (error) {
      console.debug(`restyle left a torn-down declaration: ${error}`);
    }
  }

  forget(style) {
    this.blocks.delete(style);
  }

  restoreAll() {
    for (const style of [...this.blocks.keys()]) {
      this.restore(style);
    }
  }
}

function kept(style, property) {
  const value = style.getPropertyValue(property);
  return value === "" ? null : { value, priority: style.getPropertyPriority(property) };
}

class Variables {
  constructor() {
    this.definitions = new Map();
    this.defined = new Map();
    this.roles = new Map();
    this.channelRoles = new Map();
    this.pending = new Set();
  }

  define(name, style) {
    let styles = this.definitions.get(name);
    if (!styles) {
      styles = new Set();
      this.definitions.set(name, styles);
    }
    if (!styles.has(style)) {
      styles.add(style);
      let names = this.defined.get(style);
      if (!names) {
        names = new Set();
        this.defined.set(style, names);
      }
      names.add(name);
      if (this.roles.has(name) || this.channelRoles.has(name)) {
        this.pending.add(name);
      }
    }
  }

  undefine(style) {
    for (const name of this.defined.get(style) ?? []) {
      this.definitions.get(name)?.delete(style);
    }
    this.defined.delete(style);
  }

  use(name, role) {
    let roles = this.roles.get(name);
    if (!roles) {
      roles = new Set();
      this.roles.set(name, roles);
    }
    if (!roles.has(role)) {
      roles.add(role);
      this.pending.add(name);
    }
  }

  useChannels(name, role, kind) {
    let roles = this.channelRoles.get(name);
    if (!roles) {
      roles = new Map();
      this.channelRoles.set(name, roles);
    }
    if (!roles.has(role)) {
      roles.set(role, kind);
      this.pending.add(name);
    }
  }

  takePending() {
    const names = [...this.pending];
    this.pending.clear();
    return names;
  }
}

class Signals {
  constructor() {
    this.adaptive = false;
    this.votes = new Array(ACCENT_BINS).fill(null).map(() => ({ weight: 0, inks: [] }));
  }

  vote(ink, weight) {
    if (!ink || ink.alpha < 0.5 || ink.chroma < NEUTRAL_CHROMA * 2) {
      return;
    }
    const bin = Math.floor((ink.lch.hue / 360) * ACCENT_BINS) % ACCENT_BINS;
    const votes = this.votes[bin];
    votes.weight += weight * Math.min(1, ink.chroma / REFERENCE_CHROMA);
    if (votes.inks.length < 32) {
      votes.inks.push(ink);
    }
  }

  accent() {
    let best = -1;
    let weight = 0;
    for (let bin = 0; bin < ACCENT_BINS; bin++) {
      const around = [-1, 0, 1].reduce((sum, step) => sum + this.votes[(bin + step + ACCENT_BINS) % ACCENT_BINS].weight, 0);
      if (around > weight) {
        weight = around;
        best = bin;
      }
    }
    if (weight < ACCENT_QUORUM) {
      return null;
    }
    const inks = this.votes[best].inks.length ? this.votes[best].inks : this.votes[(best + 1) % ACCENT_BINS].inks;
    if (!inks.length) {
      return null;
    }
    const lch = inks.map(ink => ink.lch);
    const mean = key => lch.reduce((sum, value) => sum + value[key], 0) / lch.length;
    return { hue: ((best + 0.5) * 360) / ACCENT_BINS, chroma: mean("chroma"), lightness: mean("lightness") };
  }
}

class Declarations {
  constructor(context) {
    this.context = context;
  }

  visit(style, selector, roles = PROPERTY_ROLES, rewriter = this.context.rewriter) {
    const { ledger, variables, signals } = this.context;
    const properties = [];
    for (let at = 0; at < style.length; at++) {
      properties.push(style.item(at));
    }
    let pending = false;
    const label = properties.includes("color") ? parseColor(ledger.original(style, "color")?.value?.trim() ?? "") : null;
    if (properties.some(property => MASKS.has(property))) {
      roles = new Map([...roles, ["background-color", Role.Text]]);
    }
    for (const property of properties) {
      if (property.startsWith("--")) {
        if (!isOwnVariable(property)) {
          variables.define(property, style);
          if (ACCENT_NAME.test(property)) {
            signals.vote(parseColor(ledger.original(style, property)?.value?.trim() ?? ""), 2);
          }
        }
        continue;
      }
      if (property === COLOR_SCHEME) {
        this.#scheme(style, selector);
        continue;
      }
      const role = roles.get(property) ?? (GLYPH_PROPERTIES.has(property) ? Role.Background : null);
      if (!role) {
        continue;
      }
      const original = ledger.original(style, property);
      if (!original) {
        continue;
      }
      if (original.value === "") {
        pending = true;
        continue;
      }
      this.#vote(property, original.value, selector);
      let rewritten = rewriter.rewrite(original.value, role, label);
      if (GLYPH_PROPERTIES.has(property) && original.value.includes("url(")) {
        const base = this.context.baseOf(style);
        rewritten = this.context.glyphs.replaced(rewritten, base);
        this.context.glyphs.watch(style, property, original.value, base, selector);
      }
      if (rewritten !== original.value) {
        ledger.write(style, property, rewritten, original.priority);
      }
    }
    if (pending) {
      for (const [shorthand, role] of SHORTHAND_ROLES) {
        const original = ledger.original(style, shorthand);
        if (original?.value.includes("var(")) {
          const rewritten = rewriter.rewrite(original.value, role);
          if (rewritten !== original.value) {
            ledger.write(style, shorthand, rewritten, original.priority);
          }
        }
      }
    }
  }

  #vote(property, value, selector) {
    if (!selector) {
      return;
    }
    const signals = this.context.signals;
    if (property === "color" && LINK_SELECTOR.test(selector)) {
      signals.vote(parseColor(value.trim()), 1);
    } else if (property === "background-color" && BUTTON_SELECTOR.test(selector)) {
      signals.vote(parseColor(value.trim()), 1);
    }
  }

  #scheme(style, selector) {
    const { ledger, mapper, theme, signals } = this.context;
    const original = ledger.original(style, COLOR_SCHEME);
    if (!original?.value) {
      return;
    }
    const value = original.value.toLowerCase();
    const wanted = theme.dark ? "dark" : "light";
    if (selector && ROOT_SELECTOR.test(selector) && value.includes(wanted)) {
      signals.adaptive = true;
    }
    if (mapper.invert && !value.includes(wanted) && value !== "normal") {
      ledger.write(style, COLOR_SCHEME, wanted, original.priority);
    }
  }

  settleVariables() {
    const { ledger, variables } = this.context;
    const rewriter = this.context.rewriter;
    for (let round = 0; round < VARIABLE_ROUNDS && variables.pending.size; round++) {
      for (const name of variables.takePending()) {
        const styles = variables.definitions.get(name) ?? new Set();
        const roles = variables.roles.get(name) ?? new Set();
        const channels = variables.channelRoles.get(name) ?? new Map();
        for (const style of styles) {
          const original = ledger.original(style, name);
          if (!original?.value) {
            continue;
          }
          for (const role of roles) {
            ledger.write(style, roleVariable(name, role), rewriter.rewrite(original.value, role), original.priority);
          }
          for (const [role, kind] of channels) {
            const value = original.value.includes("var(")
              ? this.#channelReferences(original.value, role, kind)
              : rewriter.channels(original.value.trim(), role, kind);
            ledger.write(style, channelVariable(name, role), value, original.priority);
          }
        }
      }
    }
  }

  #channelReferences(text, role, kind) {
    const variables = this.context.variables;
    let output = "";
    let at = 0;
    while (at < text.length) {
      const start = text.indexOf("var(", at);
      if (start < 0) {
        output += text.slice(at);
        break;
      }
      const close = closingParenthesis(text, start + 3);
      const inner = text.slice(start + 4, close);
      const name = splitTopLevel(inner, ",")[0].trim();
      output += text.slice(at, start);
      if (name.startsWith("--") && !isOwnVariable(name)) {
        variables.useChannels(name, role, kind);
        output += `var(${channelVariable(name, role)}, var(${inner}))`;
      } else {
        output += text.slice(start, close + 1);
      }
      at = close + 1;
    }
    return output;
  }
}

const GROUPING_RULES = new Set([
  "CSSMediaRule",
  "CSSSupportsRule",
  "CSSContainerRule",
  "CSSLayerBlockRule",
  "CSSScopeRule",
  "CSSStartingStyleRule",
  "CSSMozDocumentRule",
]);

class Stylesheets {
  constructor(context) {
    this.context = context;
    this.declarations = context.declarations;
    this.sheets = new Map();
  }

  process(sheet) {
    if (this.sheets.has(sheet)) {
      return false;
    }
    let rules;
    try {
      rules = sheet.cssRules;
    } catch {
      return false;
    }
    const styles = new Set();
    this.sheets.set(sheet, styles);
    this.#walk(rules, styles);
    return true;
  }

  processRule(sheet, rule) {
    let styles = this.sheets.get(sheet);
    if (!styles) {
      styles = new Set();
      this.sheets.set(sheet, styles);
    }
    this.#rule(rule, styles);
  }

  reprocess(sheet) {
    this.forget(sheet);
    this.process(sheet);
  }

  forget(sheet) {
    const styles = this.sheets.get(sheet);
    if (!styles) {
      return;
    }
    this.sheets.delete(sheet);
    for (const style of styles) {
      this.context.ledger.restore(style);
      this.context.variables.undefine(style);
    }
  }

  clear() {
    this.sheets.clear();
  }

  known() {
    return [...this.sheets.keys()];
  }

  #walk(rules, styles) {
    for (let at = 0; at < rules.length; at++) {
      this.#rule(rules[at], styles);
    }
  }

  #rule(rule, styles) {
    const kind = this.context.className(rule);
    switch (kind) {
      case "CSSStyleRule":
        this.#based(rule);
        styles.add(rule.style);
        this.declarations.visit(rule.style, rule.selectorText);
        if (rule.cssRules?.length) {
          this.#walk(rule.cssRules, styles);
        }
        return;
      case "CSSNestedDeclarations":
      case "CSSPageRule":
        this.#based(rule);
        styles.add(rule.style);
        this.declarations.visit(rule.style, null);
        return;
      case "CSSKeyframesRule":
        for (let at = 0; at < rule.cssRules.length; at++) {
          styles.add(rule.cssRules[at].style);
          this.declarations.visit(rule.cssRules[at].style, null);
        }
        return;
      case "CSSImportRule":
        if (rule.styleSheet) {
          this.process(rule.styleSheet);
        }
        return;
      default:
        if (GROUPING_RULES.has(kind)) {
          this.#condition(rule);
          this.#walk(rule.cssRules, styles);
        }
    }
  }

  #based(rule) {
    const href = rule.parentStyleSheet?.href;
    if (href) {
      this.context.bases.set(rule.style, href);
    }
  }

  #condition(rule) {
    const condition = rule.conditionText ?? "";
    if (!condition.includes("prefers-color-scheme")) {
      return;
    }
    const wanted = this.context.theme.dark ? "dark" : "light";
    if (condition.includes(wanted)) {
      this.context.signals.adaptive = true;
    }
  }
}
