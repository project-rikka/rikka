import type { AstroIntegration } from "astro";

const IMAGES = [
  "favicon.ico",
  "icon.png",
  "apple-touch-icon.png",
  "face.png",
  "og.png",
];

export function brandImages(): AstroIntegration {
  return {
    name: "rikka-brand-images",
    hooks: {
      "astro:config:setup": ({ injectRoute }) => {
        for (const image of IMAGES) {
          injectRoute({
            pattern: `/${image}`,
            entrypoint: new URL(`../brand/routes/${image}.ts`, import.meta.url),
            prerender: true,
          });
        }
      },
    },
  };
}
