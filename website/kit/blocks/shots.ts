import { join } from "node:path";
import type { ImageMetadata } from "astro";

export interface Shot {
  readonly image: ImageMetadata;
  readonly file: string;
}

interface Shelf {
  readonly folder: string;
  readonly modules: Readonly<Record<string, ImageMetadata>>;
}

export function shelf({ folder, modules }: Shelf) {
  return (name: string): Shot => {
    const image = modules[`/${folder}/${name}.webp`];
    if (!image) {
      throw new Error(`shots: no picture named ${name} in ${folder}`);
    }
    return { image, file: join(process.cwd(), folder, `${name}.webp`) };
  };
}

export function srcWidths(
  image: ImageMetadata,
  candidates: readonly number[],
): number[] {
  return [...candidates.filter((width) => width < image.width), image.width];
}
