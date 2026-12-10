const SOURCES = import.meta.glob<string>("../icons/*.svg", {
  query: "?raw",
  import: "default",
  eager: true,
});

const FILE = /\/([a-z0-9_-]+)\.svg$/;

const DRAWING =
  /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" width="\d+" height="\d+" viewBox="([-\d. ]+)"><path d="([^"]+)"\/><\/svg>\n?$/;

const DRAW_COMMAND =
  "bazel run //crates/graphics/rikka-symbols-scanner -- outlined <MaterialSymbolsRounded.codepoints> <MaterialSymbolsRounded.ttf> <name> website/minecraft/src/icons/<name>.svg";

export interface Glyph {
  readonly name: string;
  readonly viewBox: string;
  readonly path: string;
}

export const glyphs: readonly Glyph[] = Object.entries(SOURCES).map(
  ([file, source]) => {
    const name = FILE.exec(file)?.[1];
    const drawing = DRAWING.exec(source);
    if (name === undefined || drawing === null) {
      throw new Error(
        `icons: ${file} is not a single-path drawing from rikka-symbols-scanner`,
      );
    }
    return { name, viewBox: drawing[1]!, path: drawing[2]! };
  },
);

const named = new Set(glyphs.map((glyph) => glyph.name));

export function iconId(name: string): string {
  if (!named.has(name)) {
    throw new Error(`icons: no ${name}.svg; draw it with ${DRAW_COMMAND}`);
  }
  return `icon-${name}`;
}
