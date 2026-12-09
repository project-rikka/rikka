import { defineConfig } from "astro/config";
import { rikkaThemes, servedDirectories, workspaceRoot } from "../kit/config";
import { brandImages } from "../kit/plugins/brand";
import { contentSecurityPolicy, STATIC_SITE_POLICY } from "../kit/plugins/csp";
import { responseHeaders } from "../kit/plugins/headers";
import { rikkaTheme } from "../kit/plugins/theme";
import { sites } from "../kit/project";
import { workspaceText } from "./plugins/workspace";

export default defineConfig({
  site: sites.home,
  cacheDir: "./.astro/cache",
  compressHTML: true,
  devToolbar: { enabled: false },
  integrations: [
    brandImages(),
    contentSecurityPolicy(STATIC_SITE_POLICY),
    responseHeaders(),
  ],
  vite: {
    cacheDir: "./.astro/vite",
    plugins: [workspaceText(workspaceRoot), rikkaTheme(rikkaThemes)],
    resolve: { preserveSymlinks: true },
    server: { fs: { allow: servedDirectories } },
  },
});
