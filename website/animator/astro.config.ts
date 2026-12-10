import { defineConfig } from "astro/config";
import { rikkaThemes, servedDirectories } from "../kit/config";
import { brandImages } from "../kit/plugins/brand";
import { contentSecurityPolicy, STATIC_SITE_POLICY } from "../kit/plugins/csp";
import { responseHeaders } from "../kit/plugins/headers";
import { rikkaTheme } from "../kit/plugins/theme";
import { sites } from "../kit/project";

export default defineConfig({
  site: sites.animator,
  cacheDir: "./.astro/cache",
  compressHTML: true,
  devToolbar: { enabled: false },
  integrations: [
    brandImages({
      title: "Rikka Animator",
      titleSize: 96,
      tagline: ["Animate 3D characters to music,", "then export a video."],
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
