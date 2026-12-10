import type { AstroIntegration } from "astro";
import type { Plugin } from "vite";
import { RIKKA_CARD, type CardText } from "../brand/card";

const IMAGES = [
  "favicon.ico",
  "icon.png",
  "apple-touch-icon.png",
  "face.png",
  "og.png",
];

const CARD_MODULE = "virtual:rikka-card";

function cardText(text: CardText): Plugin {
  return {
    name: "rikka-card-text",
    resolveId(id) {
      return id === CARD_MODULE ? `\0${id}` : undefined;
    },
    load(id) {
      return id === `\0${CARD_MODULE}`
        ? `export default ${JSON.stringify(text)};\n`
        : undefined;
    },
  };
}

export function brandImages(text: CardText = RIKKA_CARD): AstroIntegration {
  return {
    name: "rikka-brand-images",
    hooks: {
      "astro:config:setup": ({ injectRoute, updateConfig }) => {
        updateConfig({ vite: { plugins: [cardText(text)] } });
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
