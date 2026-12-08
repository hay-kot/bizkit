/** The URL without `?name=...`, keeping the path and the other params. */
export function withoutParam(path: string, query: URLSearchParams, name: string): string {
  const rest = new URLSearchParams(query);
  rest.delete(name);
  const text = rest.toString();
  return text ? `${path}?${text}` : path;
}
