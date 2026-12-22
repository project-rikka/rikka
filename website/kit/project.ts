export const sites = {
  home: "https://rikka.sh",
  docs: "https://docs.rikka.sh",
  animator: "https://animator.rikka.sh",
} as const;

export const project = {
  name: "Rikka",
  description: "A Wayland desktop for NixOS with its own compositor.",
  repository: "https://github.com/project-rikka/rikka",
  discord: "https://discord.gg/m39vzmyg5J",
  docs: `${sites.docs}/`,
  newSystem: `${sites.docs}/installation/new-system/`,
  existingNixos: `${sites.docs}/installation/existing-nixos/`,
} as const;

export const mascot = {
  alt: "Rikka, the project mascot: a girl with long silver-blue hair and a snowflake hair clip, in a white coat and skirt.",
  repository: "https://github.com/project-rikka/rikka-chan",
} as const;
