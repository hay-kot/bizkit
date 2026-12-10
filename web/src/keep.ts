/**
 * The new list, with each item that did not change replaced by the object already shown: lists render rows by
 * identity, so an unchanged row stays in the page instead of being drawn again.
 */
export function keepUnchanged<T extends { id: string }>(old: T[] | undefined, next: T[]): T[] {
  return next.map((item) => {
    const same = old?.find((was) => was.id === item.id);
    return same && JSON.stringify(same) === JSON.stringify(item) ? same : item;
  });
}
