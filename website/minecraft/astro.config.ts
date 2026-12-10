import { defineConfig } from "astro/config";
import { rikkaThemes, servedDirectories } from "../kit/config";
import { brandImages } from "../kit/plugins/brand";
import { contentSecurityPolicy, STATIC_SITE_POLICY } from "../kit/plugins/csp";
import { responseHeaders } from "../kit/plugins/headers";
import { rikkaTheme } from "../kit/plugins/theme";
import { sites } from "../kit/project";

export default defineConfig({
  site: sites.minecraft,
  cacheDir: "./.astro/cache",
  compressHTML: true,
  devToolbar: { enabled: false },
  integrations: [
    brandImages({
      title: "Rikka Client",
      titleSize: 96,
      tagline: [
        "Minecraft with 70+ mods built in.",
        "Joins servers back to 1.7.10.",
      ],
    }),
    contentSecurityPolicy(STATIC_SITE_POLICY),
    responseHeaders(),
  ],
  vite: {
    cacheDir: "./.astro/vite",
    plugins: [rikkaTheme(rikkaThemes)],
    resolve: { preserveSymlinks: true },
    server: { fs: { allow: servedDirectories } },
  },
});
