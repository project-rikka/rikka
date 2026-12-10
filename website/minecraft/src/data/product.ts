import { game, menuText } from "./client";
import { mods } from "./mods";
import { templates } from "./hud";

const OLDEST_SERVER = "1.7.10";

export const product = {
  name: menuText("title"),
  modCount: mods.length,
  templateCount: templates.length,
  disclaimer:
    "Not an official Minecraft product. Not approved by or associated with Mojang or Microsoft.",
} as const;

export const tagline = `Minecraft ${game.version} with ${product.modCount} mods built in. Joins servers back to ${OLDEST_SERVER}, and runs lighter than vanilla.`;

export const lead = `${product.name} is Minecraft ${game.version} with ${product.modCount} mods already inside. It joins servers all the way back to ${OLDEST_SERVER}, and it's faster than vanilla out of the box.`;
