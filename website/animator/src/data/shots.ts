import type { ImageMetadata } from "astro";
import { shelf } from "@kit/blocks/shots";

export const shot = shelf({
  folder: "src/assets/shots",
  modules: import.meta.glob<ImageMetadata>("/src/assets/shots/**/*.webp", {
    eager: true,
    import: "default",
  }),
});
