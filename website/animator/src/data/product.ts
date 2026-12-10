import { componentRelease } from "@kit/release";

export const product = {
  name: "Rikka Animator",
  tagline:
    "Animate 3D characters to music, then export a video. Opens MMD, VRM and FBX models, and plays any motion on any of them.",
  description:
    "Rikka Animator poses and animates 3D characters with music and camera work, and exports video or motion files. It opens PMX, VRM, FBX and glTF models and fits any motion to any of them.",
} as const;

export const release = componentRelease("animator");
