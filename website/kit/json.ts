import { readFileSync } from "node:fs";
import { join } from "node:path";

type Json = Readonly<Record<string, unknown>>;

const WORKSPACE = join(process.cwd(), "../..");

export function readWorkspaceJson(path: string): Json {
  const value: unknown = JSON.parse(
    readFileSync(join(WORKSPACE, path), "utf8"),
  );
  return object(value, path);
}

export function object(value: unknown, where: string): Json {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new Error(`${where} must be an object`);
  }
  return value as Json;
}

export function string(value: unknown, where: string): string {
  if (typeof value !== "string" || value === "") {
    throw new Error(`${where} must be a non-empty string`);
  }
  return value;
}
