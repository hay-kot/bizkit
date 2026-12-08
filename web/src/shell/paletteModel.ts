import type { PaletteRow } from "../modules/types";

const words = (text: string) => text.toLowerCase().split(/\s+/).filter(Boolean);

/**
 * The rows that match `query`: every word of it must appear in a row's label, group, kind or keywords. A row
 * whose label starts with a word comes before one that only contains it. Without a query, every row in order.
 */
export function filterRows(rows: readonly PaletteRow[], query: string): PaletteRow[] {
  const wanted = words(query);
  if (!wanted.length) return [...rows];
  const scored: { row: PaletteRow; rank: number; at: number }[] = [];
  for (const [at, row] of rows.entries()) {
    const label = row.label.toLowerCase();
    const haystack = [label, row.group, row.kind ?? "", ...(row.keywords ?? [])]
      .join(" ")
      .toLowerCase();
    if (!wanted.every((word) => haystack.includes(word))) continue;
    const rank = wanted.every((word) => label.startsWith(word))
      ? 0
      : wanted.every((word) => label.includes(word))
        ? 1
        : 2;
    scored.push({ row, rank, at });
  }
  return scored.toSorted((a, b) => a.rank - b.rank || a.at - b.at).map((entry) => entry.row);
}

/** The row after moving `by` from `active` in a list of `size`, wrapping at both ends. -1 when the list is empty. */
export function moveActive(active: number, by: number, size: number): number {
  if (size === 0) return -1;
  return ((((active < 0 ? (by > 0 ? -1 : 0) : active) + by) % size) + size) % size;
}
