import type { Feature } from "@kit/blocks/FeatureGrid.astro";
import { shot } from "./shots";

export const features: readonly Feature[] = [
  {
    title: "Pose by dragging",
    summary:
      "Drag a hand, the hips or the head, and the body follows within its joint limits. Hands and faces have presets.",
    shot: shot("posing"),
    alt: "Rings around MANUKA's wrist, with the hand card open on the Peace preset.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Library",
    summary:
      "Browse models, motions, stages and music in your folders. Motion thumbnails are previewed on your character.",
    shot: shot("library"),
    alt: "The library sidebar showing three dance motions previewed on MANUKA.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "Cloth and hair",
    summary:
      "Skirts, sleeves, hair and tails are detected automatically and simulated on the GPU. Paint to pin or free parts of the cloth. PMX rigid bodies and VRM spring bones are also supported.",
    shot: shot("cloth"),
    alt: "MANUKA covered in colored points marking cloth and hair, beside the list of detected pieces.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Effects",
    summary:
      "Add sky, fog, particles, bloom and color grading as cards. Hover over an effect to preview it in your scene.",
    shot: shot("effects"),
    alt: "Petals falling in the viewport, with sky, fog and petal cards in the Effects tab.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Node editor",
    summary:
      "Edit the world, composite and material node graphs behind the effect cards.",
    shot: shot("nodes"),
    alt: "The composite graph: exposure, motion blur, depth of field, glow, grade, tone map and lens finish.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Export",
    summary:
      "Export video with your GPU's encoder, or export motion files for other software.",
    shot: shot("export"),
    alt: "The Export Video dialog set to 1920 × 1080, 30 fps, MP4 with H.264.",
    framing: "screen",
    span: "narrow",
  },
  {
    title: "Music and sound",
    summary:
      "Arrange, cut and fade multiple tracks, and keyframe their volume. Sounds placed in the scene change with the camera position.",
    shot: shot("sound"),
    alt: "Motion keys above two sound tracks with waveforms on the same time axis.",
    framing: "screen",
    span: "full",
  },
];
