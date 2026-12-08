// The slices of `bun:test` and `node:fs` the unit tests use, so `tsc` checks them without @types/bun
// or @types/node.
declare module "bun:test" {
  type Matchers = {
    toBe(expected: unknown): void;
    toEqual(expected: unknown): void;
    toContain(expected: unknown): void;
    toBeDefined(): void;
    toBeUndefined(): void;
    toBeTruthy(): void;
    toBeGreaterThan(expected: number): void;
    toThrow(expected?: string): void;
    not: Matchers;
  };
  export function expect(actual: unknown, message?: string): Matchers;
  export function test(name: string, run: () => void | Promise<void>): void;
  export function describe(name: string, run: () => void): void;
}

declare module "node:fs" {
  export function readdirSync(
    path: string,
    options: { withFileTypes: true },
  ): { name: string; isDirectory(): boolean }[];
  export function readFileSync(path: string, encoding: "utf8"): string;
}

declare module "node:path" {
  export function join(...parts: string[]): string;
}

// Vite's config runs in node and reads one variable.
declare const process: { env: Record<string, string | undefined> };
