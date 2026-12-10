import type { Feature } from "@kit/blocks/FeatureGrid.astro";
import { shot } from "./shots";

export const features: readonly Feature[] = [
  {
    title: "Pose by dragging",
    summary:
      "Grab a hand, the hips or the head and the body follows. Joint limits keep elbows and knees natural, and hands and faces have presets.",
    shot: shot("posing"),
    alt: "Rings around MANUKA's wrist, with the hand card open on the Peace preset.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Library",
    summary:
      "Models, motions, stages and music from your folders. Motion thumbnails play on the character you are animating.",
    shot: shot("library"),
    alt: "The library sidebar showing three dance motions previewed on MANUKA.",
    framing: "popup",
    span: "narrow",
  },
  {
    title: "Cloth and hair",
    summary:
      "Skirts, sleeves, hair and tails are found by themselves and simulated on the GPU. Paint where cloth is pinned or free. PMX rigid bodies and VRM spring bones work too.",
    shot: shot("cloth"),
    alt: "MANUKA covered in coloured points marking cloth and hair, beside the list of detected pieces.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Effects",
    summary:
      "Sky, fog, particles, bloom and colour grading, added as cards. Hover one in the list to see it in your scene first.",
    shot: shot("effects"),
    alt: "Petals falling in the viewport, with sky, fog and petal cards in the Effects tab.",
    framing: "screen",
    span: "half",
  },
  {
    title: "Node editor",
    summary:
      "Every card is a node underneath. Open the world, composite or material graph when you want full control.",
    shot: shot("nodes"),
    alt: "The composite graph: exposure, motion blur, depth of field, glow, grade, tone map and lens finish.",
    framing: "screen",
    span: "wide",
  },
  {
    title: "Export",
    summary:
      "Render with your graphics card's encoder, or bake motion back out for other programs.",
    shot: shot("export"),
    alt: "The Export Video dialog set to 1920 × 1080, 30 fps, MP4 with H.264.",
    framing: "screen",
    span: "narrow",
  },
  {
    title: "Music and sound",
    summary:
      "Lay several tracks under the timeline, cut and fade them, and key their volume. Place a sound in the scene and it moves with the camera.",
    shot: shot("sound"),
    alt: "Motion keys above two sound tracks with waveforms on the same time axis.",
    framing: "screen",
    span: "full",
  },
];
