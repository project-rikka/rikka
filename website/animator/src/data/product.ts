import { componentRelease } from "@kit/release";

export const product = {
  name: "Rikka Animator",
  tagline:
    "Animate 3D characters to music and export videos. Use the same motion on MMD, VRM and FBX models.",
  description:
    "Pose and animate 3D characters with music and camera work, then export video or motion files. Supports PMX, VRM, FBX and glTF models.",
} as const;

export const release = componentRelease("animator");
