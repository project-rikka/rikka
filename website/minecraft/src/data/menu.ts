import { menuText, release } from "./client";

export type PageId = "mods" | "themes" | "hud";

export interface MenuPage {
  readonly id: PageId;
  readonly icon: string;
  readonly title: string;
}

export interface NavGroup {
  readonly header: string;
  readonly pages: readonly MenuPage[];
}

export const DEFAULT_PAGE: PageId = "mods";

export const navigation: readonly NavGroup[] = [
  {
    header: menuText("nav.client"),
    pages: [{ id: "mods", icon: "extension", title: menuText("nav.mods") }],
  },
  {
    header: menuText("nav.personalization"),
    pages: [
      { id: "themes", icon: "palette", title: menuText("nav.themes") },
      { id: "hud", icon: "brush", title: menuText("nav.hud") },
    ],
  },
];

export const pages: readonly MenuPage[] = navigation.flatMap(
  (group) => group.pages,
);

export const labels = {
  title: menuText("title"),
  version: release.version,
  close: menuText("close"),
  search: menuText("search"),
  editHud: menuText("nav.edit_hud"),
  all: menuText("category.all"),
  empty: menuText("mods.empty"),
  background: menuText("themes.background"),
  theme: menuText("themes.theme"),
  preview: menuText("hud.preview"),
  templates: menuText("hud.templates"),
  accent: menuText("hud.accent"),
} as const;

const BACKGROUNDS = ["solid", "glass", "liquid"] as const;

export const backgrounds = BACKGROUNDS.map((value) => ({
  value,
  label: menuText(`themes.background.${value}`),
}));
