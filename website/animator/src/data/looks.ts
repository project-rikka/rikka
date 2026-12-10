import type { ShowcaseItem } from "@kit/blocks/Showcase.astro";
import { shot } from "./shots";

function look(id: string, label: string, alt: string): ShowcaseItem {
  return { id, label, image: shot(`looks/${id}`).image, alt };
}

export const looks: readonly ShowcaseItem[] = [
  look(
    "clear-sky",
    "Clear sky",
    "MANUKA standing on calm water under a physical sky with drifting clouds.",
  ),
  look(
    "evening",
    "Evening",
    "The same scene with the sun lowered, warm light on the character and the clouds.",
  ),
  look(
    "petals",
    "Petals",
    "The same scene with cherry petals falling around the character.",
  ),
  look(
    "plain",
    "Plain",
    "The same pose on a plain white background with a soft ground shadow, as MMD shows it.",
  ),
];
