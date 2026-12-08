/** An invite may be used by 1 to 50 people. */
export function validMaxUses(text: string): boolean {
  const n = Number(text);
  return text.trim() !== "" && Number.isInteger(n) && n >= 1 && n <= 50;
}

/** An API token name is 1 to 64 characters. */
export function validTokenName(name: string): boolean {
  const n = name.trim().length;
  return n >= 1 && n <= 64;
}
