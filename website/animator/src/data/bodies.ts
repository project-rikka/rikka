import type { Shot } from "@kit/blocks/shots";
import { shot } from "./shots";

export interface Body {
  readonly format: string;
  readonly model: string;
  readonly author: string;
  readonly shot: Shot;
  readonly alt: string;
}

export const bodies: readonly Body[] = [
  {
    format: "PMX",
    model: "Sour式初音ミク",
    author: "Sour",
    shot: shot("bodies/pmx"),
    alt: "Hatsune Miku from a PMX file, one arm stretched out mid-dance.",
  },
  {
    format: "VRM",
    model: "MANUKA",
    author: "JINGO",
    shot: shot("bodies/vrm"),
    alt: "MANUKA from a VRM file in the same pose at the same frame.",
  },
];

export interface FormatRow {
  readonly kind: string;
  readonly formats: string;
}

export const formats: readonly FormatRow[] = [
  {
    kind: "Models",
    formats:
      "PMX, VRM 0.x and 1.0, FBX, glTF, GLB, Blender, STL, Unity packages",
  },
  { kind: "Motions", formats: "VMD, VRMA, BVH, FBX, glTF" },
  {
    kind: "Export",
    formats:
      "MP4, MKV or MOV in H.264, H.265 or AV1, and motion as VMD, VRMA, BVH, FBX or glTF",
  },
];
