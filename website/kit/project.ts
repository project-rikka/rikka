export const sites = {
  home: "https://rikka.sh",
  docs: "https://docs.rikka.sh",
  minecraft: "https://mc.rikka.sh",
  animator: "https://animator.rikka.sh",
} as const;

export const project = {
  name: "Rikka",
  description:
    "Wayland compositor and desktop on NixOS, built for clean UI and usability.",
  repository: "https://github.com/project-rikka/rikka",
  discord: "https://discord.gg/m39vzmyg5J",
  download: "https://github.com/project-rikka/rikka/releases/latest",
  docs: `${sites.docs}/`,
  newSystem: `${sites.docs}/installation/new-system/`,
  existingNixos: `${sites.docs}/installation/existing-nixos/`,
} as const;

export const mascot = {
  alt: "Rikka, the project mascot: a girl with long silver-blue hair and a snowflake hair clip, in a white coat and skirt.",
  repository: "https://github.com/project-rikka/rikka-chan",
} as const;
