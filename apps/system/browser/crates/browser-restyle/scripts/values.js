const NAMED_COLORS = new Set(
  (
    "aliceblue antiquewhite aqua aquamarine azure beige bisque black blanchedalmond blue blueviolet brown " +
    "burlywood cadetblue chartreuse chocolate coral cornflowerblue cornsilk crimson cyan darkblue darkcyan " +
    "darkgoldenrod darkgray darkgreen darkgrey darkkhaki darkmagenta darkolivegreen darkorange darkorchid " +
    "darkred darksalmon darkseagreen darkslateblue darkslategray darkslategrey darkturquoise darkviolet " +
    "deeppink deepskyblue dimgray dimgrey dodgerblue firebrick floralwhite forestgreen fuchsia gainsboro " +
    "ghostwhite gold goldenrod gray green greenyellow grey honeydew hotpink indianred indigo ivory khaki " +
    "lavender lavenderblush lawngreen lemonchiffon lightblue lightcoral lightcyan lightgoldenrodyellow " +
    "lightgray lightgreen lightgrey lightpink lightsalmon lightseagreen lightskyblue lightslategray " +
    "lightslategrey lightsteelblue lightyellow lime limegreen linen magenta maroon mediumaquamarine " +
    "mediumblue mediumorchid mediumpurple mediumseagreen mediumslateblue mediumspringgreen " +
    "mediumturquoise mediumvioletred midnightblue mintcream mistyrose moccasin navajowhite navy oldlace " +
    "olive olivedrab orange orangered orchid palegoldenrod palegreen paleturquoise palevioletred " +
    "papayawhip peachpuff peru pink plum powderblue purple rebeccapurple red rosybrown royalblue " +
    "saddlebrown salmon sandybrown seagreen seashell sienna silver skyblue slateblue slategray slategrey " +
    "snow springgreen steelblue tan teal thistle tomato turquoise violet wheat white whitesmoke yellow " +
    "yellowgreen"
  ).split(" ")
);

const COLOR_FUNCTIONS = new Set(["rgb", "rgba", "hsl", "hsla", "hwb", "lab", "lch", "oklab", "oklch", "color"]);
const OPAQUE_FUNCTIONS = new Set(["url", "image-set", "-webkit-image-set", "src", "image", "attr", "env"]);
const MIXING_FUNCTIONS = new Set(["color-mix", "light-dark"]);
const HEX_LENGTHS = new Set([3, 4, 6, 8]);
const PREFIX = "--rk-";

function roleVariable(name, role) {
  return `${PREFIX}${role}-${name.slice(2)}`;
}

function channelVariable(name, role) {
  return `${PREFIX}${role}-ch-${name.slice(2)}`;
}

function isOwnVariable(name) {
  return name.startsWith(PREFIX);
}

function closingParenthesis(text, open) {
  let depth = 0;
  for (let at = open; at < text.length; at++) {
    const char = text[at];
    if (char === '"' || char === "'") {
      at = closingQuote(text, at);
    } else if (char === "(") {
      depth += 1;
    } else if (char === ")") {
      depth -= 1;
      if (depth === 0) {
        return at;
      }
    }
  }
  return text.length;
}

function closingQuote(text, open) {
  const quote = text[open];
  for (let at = open + 1; at < text.length; at++) {
    if (text[at] === "\\") {
      at += 1;
    } else if (text[at] === quote) {
      return at;
    }
  }
  return text.length;
}

function splitTopLevel(text, separator) {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let at = 0; at < text.length; at++) {
    const char = text[at];
    if (char === '"' || char === "'") {
      at = closingQuote(text, at);
    } else if (char === "(") {
      depth += 1;
    } else if (char === ")") {
      depth -= 1;
    } else if (char === separator && depth === 0) {
      parts.push(text.slice(start, at));
      start = at + 1;
    }
  }
  parts.push(text.slice(start));
  return parts;
}

function isIdentifierStart(char) {
  return /[A-Za-z_-]/.test(char) || char > "\x7f";
}

function readIdentifier(text, start) {
  let at = start;
  while (at < text.length && /[\w-]/.test(text[at])) {
    at += 1;
  }
  return at;
}

class Rewriter {
  constructor(mapper, uses) {
    this.mapper = mapper;
    this.uses = uses;
  }

  rewrite(text, role, label = null) {
    this.label = label;
    try {
      return this.#rewrite(text, role);
    } finally {
      this.label = null;
    }
  }

  #rewrite(text, role) {
    let output = "";
    let at = 0;
    while (at < text.length) {
      const char = text[at];
      if (char === '"' || char === "'") {
        const end = closingQuote(text, at);
        output += text.slice(at, end + 1);
        at = end + 1;
      } else if (char === "#") {
        const end = readIdentifier(text, at + 1);
        const token = text.slice(at, end);
        output += HEX_LENGTHS.has(end - at - 1) && /^#[0-9a-fA-F]+$/.test(token) ? this.#literal(token, role) : token;
        at = end;
      } else if (isIdentifierStart(char) && !/\d/.test(text[at - 1] ?? "")) {
        const end = readIdentifier(text, at);
        const name = text.slice(at, end);
        if (text[end] === "(") {
          const close = closingParenthesis(text, end);
          output += this.#function(name.toLowerCase(), name, text.slice(end + 1, close), role);
          at = close + 1;
        } else {
          output += NAMED_COLORS.has(name.toLowerCase()) ? this.#literal(name, role) : name;
          at = end;
        }
      } else {
        output += char;
        at += 1;
      }
    }
    return output;
  }

  #literal(token, role) {
    const ink = parseColor(token);
    return ink ? this.mapper.map(ink, role, this.label).css() : token;
  }

  #function(lower, name, inner, role) {
    if (OPAQUE_FUNCTIONS.has(lower)) {
      return `${name}(${inner})`;
    }
    if (lower === "var") {
      return this.#variable(inner, role);
    }
    const varying = inner.includes("var(");
    if (COLOR_FUNCTIONS.has(lower)) {
      if (!varying) {
        return this.#literal(`${name}(${inner})`, role);
      }
      return this.#varyingColor(lower, name, inner, role);
    }
    if (MIXING_FUNCTIONS.has(lower) && !varying) {
      const ink = parseColor(`${name}(${inner})`);
      if (ink) {
        return this.mapper.map(ink, role, this.label).css();
      }
    }
    return `${name}(${this.#rewrite(inner, role)})`;
  }

  #variable(inner, role) {
    const [head, ...rest] = splitTopLevel(inner, ",");
    const name = head.trim();
    if (!name.startsWith("--") || isOwnVariable(name)) {
      return `var(${inner})`;
    }
    this.uses.use(name, role);
    const fallback = rest.length ? `, ${this.#rewrite(rest.join(","), role)}` : "";
    return `var(${roleVariable(name, role)}, var(${name}${fallback}))`;
  }

  #varyingColor(lower, name, inner, role) {
    if (/^\s*from\s/i.test(inner)) {
      return `${name}(${this.#rewrite(inner, role)})`;
    }
    const [channels, ...alpha] = splitTopLevel(inner, "/");
    const alphaPart = alpha.length ? ` / ${alpha.join("/").trim()}` : "";
    const lone = channels.trim().match(/^var\(\s*(--[\w-]+)\s*(?:,[\s\S]*)?\)(\s*,[\s\S]*)?$/);
    if (lone && !isOwnVariable(lone[1])) {
      const variable = lone[1];
      this.uses.useChannels(variable, role, lower);
      const trailing = lone[2] ?? "";
      return `${name}(var(${channelVariable(variable, role)}, var(${variable}))${trailing}${alphaPart})`;
    }
    if (!channels.includes("var(")) {
      const ink = parseColor(`${lower.replace(/a$/, "")}(${channels})`);
      if (ink) {
        const [r, g, b] = this.mapper.map(ink, role, this.label).rgb();
        return `rgb(${r} ${g} ${b}${alphaPart})`;
      }
    }
    return `${name}(${inner})`;
  }

  channels(value, role, kind) {
    const commas = value.includes(",");
    const ink = parseColor(`${kind.replace(/a$/, "")}(${value})`);
    if (!ink) {
      return value;
    }
    const mapped = this.mapper.map(ink, role);
    const join = parts => parts.join(commas ? ", " : " ");
    switch (kind) {
      case "rgb":
      case "rgba":
        return join(mapped.rgb());
      case "hsl":
      case "hsla":
        return join(hslOf(mapped.rgb()));
      case "oklch": {
        const { lightness, chroma, hue } = mapped.lch;
        return `${round(lightness * 100, 2)}% ${round(chroma, 4)} ${round(hue, 2)}`;
      }
      case "oklab": {
        const [lightness, a, b] = mapped.lab;
        return `${round(lightness * 100, 2)}% ${round(a, 4)} ${round(b, 4)}`;
      }
      default:
        return value;
    }
  }
}

function round(value, digits) {
  const scale = 10 ** digits;
  return Math.round(value * scale) / scale;
}

function hslOf([r, g, b]) {
  const [red, green, blue] = [r, g, b].map(channel => channel / 255);
  const high = Math.max(red, green, blue);
  const low = Math.min(red, green, blue);
  const lightness = (high + low) / 2;
  const delta = high - low;
  let hue = 0;
  let saturation = 0;
  if (delta > 0) {
    saturation = delta / (1 - Math.abs(2 * lightness - 1));
    if (high === red) {
      hue = ((green - blue) / delta) % 6;
    } else if (high === green) {
      hue = (blue - red) / delta + 2;
    } else {
      hue = (red - green) / delta + 4;
    }
    hue = (hue * 60 + 360) % 360;
  }
  return [`${round(hue, 1)}`, `${round(saturation * 100, 1)}%`, `${round(lightness * 100, 1)}%`];
}
