import { access, writeFile } from "node:fs/promises";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import type { AstroIntegration } from "astro";

type Rules = Readonly<Record<string, Readonly<Record<string, string>>>>;

const FILE = "_headers";

const RULES: Rules = {
  "/*": {
    "Content-Security-Policy": "frame-ancestors 'none'",
    "Strict-Transport-Security": "max-age=31536000",
    "X-Content-Type-Options": "nosniff",
    "Referrer-Policy": "strict-origin-when-cross-origin",
  },
  "/_astro/*": {
    "Cache-Control": "public, max-age=31536000, immutable",
  },
};

function headersFile(rules: Rules): string {
  return Object.entries(rules)
    .map(([path, headers]) =>
      [
        path,
        ...Object.entries(headers).map(
          ([name, value]) => `  ${name}: ${value}`,
        ),
      ].join("\n"),
    )
    .join("\n\n")
    .concat("\n");
}

async function exists(path: string): Promise<boolean> {
  return access(path).then(
    () => true,
    () => false,
  );
}

export function responseHeaders(): AstroIntegration {
  return {
    name: "rikka-response-headers",
    hooks: {
      "astro:build:done": async ({ dir, logger }) => {
        const path = join(fileURLToPath(dir), FILE);
        if (await exists(path)) {
          throw new Error(
            `headers: ${FILE} is written here; remove public/${FILE}`,
          );
        }
        await writeFile(path, headersFile(RULES));
        logger.info(`${FILE} written for ${Object.keys(RULES).length} paths`);
      },
    },
  };
}
