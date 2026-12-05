import { realpathSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import starlight from "@astrojs/starlight";
import { defineConfig } from "astro/config";
import { contentSecurityPolicy } from "./plugins/csp";
import { readPalettes, rikkaTheme, type ThemeSources } from "./plugins/theme";
import { syntaxTheme } from "./plugins/theme/syntax";
import { workspaceText } from "./plugins/workspace";
import { locales, sidebar } from "./src/docs/structure";
import { site } from "./src/site";
import { themeColorMetas } from "./src/theme/preference";

const root = fileURLToPath(new URL(".", import.meta.url));
const workspace = join(root, "..");
const modules = realpathSync(join(root, "node_modules"));

const themeSources: ThemeSources = {
  directory: join(workspace, "crates/graphics/rikka-theme/themes"),
  light: "rikka-light",
  dark: "rikka",
};
const palettes = readPalettes(themeSources);

export default defineConfig({
  site: site.url,
  cacheDir: "./.astro/cache",
  compressHTML: true,
  devToolbar: { enabled: false },
  integrations: [
    starlight({
      title: site.name,
      description: site.description,
      defaultLocale: "root",
      locales,
      sidebar,
      social: [
        { icon: "github", label: "GitHub", href: site.repository },
        { icon: "discord", label: "Discord", href: site.discord },
      ],
      editLink: { baseUrl: `${site.repository}/edit/main/website/` },
      favicon: "/favicon.ico",
      head: [
        ...themeColorMetas(palettes).map((attrs) => ({
          tag: "meta" as const,
          attrs,
        })),
        {
          tag: "link",
          attrs: {
            rel: "icon",
            href: "/icon.png",
            type: "image/png",
            sizes: "192x192",
          },
        },
        {
          tag: "link",
          attrs: { rel: "apple-touch-icon", href: "/apple-touch-icon.png" },
        },
        {
          tag: "meta",
          attrs: { property: "og:image", content: `${site.url}/og.png` },
        },
      ],
      customCss: [
        "@fontsource-variable/inter/opsz.css",
        "@fontsource-variable/jetbrains-mono/wght.css",
        "virtual:rikka-theme.css",
        "./src/styles/tokens.css",
        "./src/styles/docs.css",
      ],
      components: {
        SiteTitle: "./src/components/docs/SiteTitle.astro",
        ThemeProvider: "./src/components/docs/ThemeProvider.astro",
        ThemeSelect: "./src/components/docs/ThemeSelect.astro",
      },
      expressiveCode: {
        themes: [syntaxTheme(palettes.dark), syntaxTheme(palettes.light)],
        styleOverrides: { borderRadius: "var(--corner-control)" },
      },
      disable404Route: true,
    }),
    contentSecurityPolicy({
      "default-src": ["'self'"],
      "script-src": ["'self'", "'wasm-unsafe-eval'"],
      "style-src-elem": ["'self'"],
      "style-src-attr": ["'unsafe-inline'"],
      "img-src": ["'self'", "data:"],
      "font-src": ["'self'"],
      "connect-src": ["'self'"],
      "object-src": ["'none'"],
      "base-uri": ["'none'"],
      "form-action": ["'none'"],
    }),
  ],
  markdown: { syntaxHighlight: false },
  vite: {
    cacheDir: "./.astro/vite",
    plugins: [workspaceText(workspace), rikkaTheme(themeSources)],
    resolve: { preserveSymlinks: true },
    server: { fs: { allow: [root, modules] } },
  },
});
