import { project } from "../project";

export const CARD = { width: 1200, height: 630 } as const;

export interface CardText {
  readonly title: string;
  readonly titleSize: number;
  readonly tagline: readonly string[];
}

export const RIKKA_CARD: CardText = {
  title: project.name,
  titleSize: 128,
  tagline: [
    "Wayland compositor and desktop on NixOS,",
    "built for clean UI and usability.",
  ],
};
