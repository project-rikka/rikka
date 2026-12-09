import starlight from "@astrojs/starlight";
import { defineConfig } from "astro/config";
import { rikkaThemes, servedDirectories } from "../kit/config";
import { brandImages } from "../kit/plugins/brand";
import { contentSecurityPolicy, STATIC_SITE_POLICY } from "../kit/plugins/csp";
import { responseHeaders } from "../kit/plugins/headers";
import { readPalettes, rikkaTheme } from "../kit/plugins/theme";
import { syntaxTheme } from "../kit/plugins/theme/syntax";
import { project, sites } from "../kit/project";
import { themeColorMetas } from "../kit/theme/preference";
import { locales, sidebar } from "./src/structure";

const palettes = readPalettes(rikkaThemes);

export default defineConfig({
  site: sites.docs,
  cacheDir: "./.astro/cache",
  compressHTML: true,
  devToolbar: { enabled: false },
  integrations: [
    starlight({
      title: project.name,
      description: project.description,
      defaultLocale: "root",
      locales,
      sidebar,
      social: [
        { icon: "github", label: "GitHub", href: project.repository },
        { icon: "discord", label: "Discord", href: project.discord },
      ],
      editLink: { baseUrl: `${project.repository}/edit/main/website/docs/` },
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
          attrs: { property: "og:image", content: `${sites.docs}/og.png` },
        },
      ],
      customCss: [
        "@fontsource-variable/inter/opsz.css",
        "@fontsource-variable/jetbrains-mono/wght.css",
        "virtual:rikka-theme.css",
        "../kit/styles/tokens.css",
        "./src/styles/docs.css",
      ],
      components: {
        SiteTitle: "./src/components/SiteTitle.astro",
        ThemeProvider: "./src/components/ThemeProvider.astro",
        ThemeSelect: "./src/components/ThemeSelect.astro",
      },
      expressiveCode: {
        themes: [syntaxTheme(palettes.dark), syntaxTheme(palettes.light)],
        styleOverrides: { borderRadius: "var(--corner-control)" },
      },
    }),
    brandImages(),
    contentSecurityPolicy(STATIC_SITE_POLICY),
    responseHeaders(),
  ],
  markdown: { syntaxHighlight: false },
  vite: {
    cacheDir: "./.astro/vite",
    plugins: [rikkaTheme(rikkaThemes)],
    resolve: { preserveSymlinks: true },
    server: { fs: { allow: servedDirectories } },
  },
});
