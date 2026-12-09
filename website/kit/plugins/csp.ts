import { createHash } from "node:crypto";
import { readdir, readFile, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { AstroIntegration } from "astro";

export type Directives = Readonly<Record<string, readonly string[]>>;

export const STATIC_SITE_POLICY: Directives = {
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
};

const INLINE_SCRIPT = /<script\b(?![^>]*\ssrc=)[^>]*>([\s\S]*?)<\/script>/g;
const INLINE_STYLE = /<style\b[^>]*>([\s\S]*?)<\/style>/g;
const CHARSET = /<meta charset="utf-8"\s*\/?>/i;
const DECLARED = /<meta[^>]+http-equiv="content-security-policy"/i;
const SCRIPTS = "script-src";
const STYLES = "style-src-elem";

function hashes(html: string, element: RegExp): string[] {
  const bodies = new Set(
    Array.from(html.matchAll(element), (match) => match[1]!),
  );
  return Array.from(
    bodies,
    (body) => `'sha256-${createHash("sha256").update(body).digest("base64")}'`,
  );
}

function policy(directives: Directives, html: string): string {
  const extra: Record<string, string[]> = {
    [SCRIPTS]: hashes(html, INLINE_SCRIPT),
    [STYLES]: hashes(html, INLINE_STYLE),
  };
  return Object.entries(directives)
    .map(([name, sources]) =>
      [name, ...sources, ...(extra[name] ?? [])].join(" "),
    )
    .join("; ");
}

function withPolicy(page: string, html: string, directives: Directives) {
  if (!CHARSET.test(html)) {
    throw new Error(`csp: ${page} has no <meta charset="utf-8">`);
  }
  const head = html.slice(0, html.indexOf("</head>"));
  if (DECLARED.test(head)) {
    throw new Error(`csp: ${page} already declares a policy`);
  }
  const meta = `<meta http-equiv="content-security-policy" content="${policy(directives, html)}">`;
  return html.replace(CHARSET, (charset) => charset + meta);
}

export function contentSecurityPolicy(
  directives: Directives,
): AstroIntegration {
  for (const required of [SCRIPTS, STYLES]) {
    if (!(required in directives)) {
      throw new Error(`csp: the policy needs a ${required} directive`);
    }
  }
  return {
    name: "rikka-content-security-policy",
    hooks: {
      "astro:build:done": async ({ dir, logger }) => {
        const root = fileURLToPath(dir);
        const pages = (await readdir(root, { recursive: true })).filter(
          (path) => path.endsWith(".html"),
        );
        await Promise.all(
          pages.map(async (page) => {
            const path = join(root, page);
            const html = await readFile(path, "utf8");
            await writeFile(path, withPolicy(page, html, directives));
          }),
        );
        logger.info(`policy written into ${pages.length} pages`);
      },
    },
  };
}
