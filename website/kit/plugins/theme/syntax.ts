import type { Palette, Role } from "./palette";
import type { Variant } from "./variant";

export interface SyntaxTheme {
  name: string;
  type: Variant;
  colors: Record<string, string>;
  tokenColors: { scope: string[]; settings: { foreground: string } }[];
}

const TOKENS: ReadonlyArray<readonly [Role, readonly string[]]> = [
  ["muted", ["comment", "punctuation"]],
  ["purple", ["keyword", "storage"]],
  [
    "cyan",
    ["keyword.operator", "entity.name.namespace", "entity.name.package"],
  ],
  ["green", ["string", "punctuation.definition.string"]],
  ["magenta", ["constant.character.escape", "constant.other.placeholder"]],
  [
    "orange",
    [
      "constant",
      "support.constant",
      "variable.other.constant",
      "variable.other.enummember",
    ],
  ],
  ["blue", ["entity.name.function", "support.function", "meta.function-call"]],
  [
    "yellow",
    [
      "entity.name.type",
      "entity.name.class",
      "support.class",
      "support.type",
      "entity.other.attribute-name",
      "meta.annotation",
    ],
  ],
  [
    "red",
    [
      "variable.other.property",
      "variable.other.member",
      "support.variable.property",
      "entity.name.tag",
    ],
  ],
  ["subtext", ["variable.parameter"]],
];

export function syntaxTheme(palette: Palette): SyntaxTheme {
  return {
    name: palette.slug,
    type: palette.variant,
    colors: {
      "editor.background": palette.colors.mantle,
      "editor.foreground": palette.colors.text,
    },
    tokenColors: TOKENS.map(([role, scope]) => ({
      scope: [...scope],
      settings: { foreground: palette.colors[role] },
    })),
  };
}
