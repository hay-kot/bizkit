import type { FieldDef, FieldKind } from "../../api";

/** The most fields a form takes, as the server checks it. */
export const MAX_FIELDS = 50;

export const KIND_OPTIONS: { value: FieldKind; label: string }[] = [
  { value: "text", label: "Text" },
  { value: "email", label: "Email" },
  { value: "url", label: "URL" },
  { value: "number", label: "Number" },
  { value: "choice", label: "Choice" },
];

/** A field as the builder edits it: everything is text or a flag, so an input can hold a half-typed value. */
export type Draft = {
  name: string;
  label: string;
  kind: FieldKind;
  required: boolean;
  maxLength: string;
  /** One option per line. */
  options: string;
  multiple: boolean;
};

export function blankDraft(): Draft {
  return {
    name: "",
    label: "",
    kind: "text",
    required: false,
    maxLength: "",
    options: "",
    multiple: false,
  };
}

export function toDrafts(fields: readonly FieldDef[]): Draft[] {
  return fields.map((field) => ({
    name: field.name,
    label: field.label ?? "",
    kind: field.kind,
    required: field.required ?? false,
    maxLength: field.max_length ? String(field.max_length) : "",
    options: (field.options ?? []).join("\n"),
    multiple: field.multiple ?? false,
  }));
}

/** The options a person typed, one per line, without blanks. */
export function optionList(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line !== "");
}

/**
 * The field list to send. Options and `multiple` only mean something for a choice, so other kinds drop them,
 * and an empty label or length is left out so the server's defaults apply.
 */
export function toFields(drafts: readonly Draft[]): FieldDef[] {
  return drafts.map((draft) => {
    const label = draft.label.trim();
    const length = Number.parseInt(draft.maxLength, 10);
    const field: FieldDef = { name: draft.name.trim(), kind: draft.kind };
    if (label) field.label = label;
    if (draft.required) field.required = true;
    if (Number.isFinite(length)) field.max_length = length;
    if (draft.kind === "choice") {
      field.options = optionList(draft.options);
      if (draft.multiple) field.multiple = true;
    }
    return field;
  });
}

/** Whether the builder holds something other than what the form has saved. */
export function changed(drafts: readonly Draft[], saved: readonly FieldDef[]): boolean {
  return JSON.stringify(toFields(drafts)) !== JSON.stringify(toFields(toDrafts(saved)));
}

/** The list with the item at `at` moved by `by` places; the same list when it can't move that way. */
export function moved<T>(list: readonly T[], at: number, by: -1 | 1): T[] {
  const to = at + by;
  const item = list[at];
  if (item === undefined || to < 0 || to >= list.length) return [...list];
  const next = [...list];
  next.splice(at, 1);
  next.splice(to, 0, item);
  return next;
}

/** A complaint about one part of one field: `name` and `must not start with _`. */
export type FieldProblem = { part: string; message: string };

/**
 * The server's field errors by the position of the field they name. A path is `fields[2].name`; one that
 * names no field position (`min_fill_ms`) is not a builder problem and is left out.
 */
export function problemsByField(
  errors: Record<string, string[]> | undefined,
): Map<number, FieldProblem[]> {
  const found = new Map<number, FieldProblem[]>();
  for (const [path, messages] of Object.entries(errors ?? {})) {
    const match = /^fields\[(\d+)\](?:\.(\w+))?$/.exec(path);
    if (!match) continue;
    const at = Number(match[1]);
    const list = found.get(at) ?? [];
    for (const message of messages) list.push({ part: match[2] ?? "", message });
    found.set(at, list);
  }
  return found;
}

/** A problem as a sentence: "name must not start with _". */
export function problemText(problem: FieldProblem): string {
  return problem.part ? `${problem.part} ${problem.message}` : problem.message;
}
