import fs from "node:fs";

/** What `dir` holds; nothing when it is missing or closed to this plugin. */
export function list(dir: string): fs.Dirent[] {
  try {
    return fs.readdirSync(dir, { withFileTypes: true });
  } catch {
    return [];
  }
}

/** The object in a JSON file; an empty one when there is none. */
export function json(file: string): Record<string, unknown> {
  try {
    const said = JSON.parse(fs.readFileSync(file, "utf8"));
    return said && typeof said === "object" ? said : {};
  } catch {
    return {};
  }
}

/** The folders in `dir`, by name, without the ones Windows and tools keep for themselves. */
export const folders = (dir: string): string[] =>
  list(dir)
    .filter((e) => (e.isDirectory() || e.isSymbolicLink()) && !/^[.$]|^System Volume Information$/i.test(e.name))
    .map((e) => e.name);
