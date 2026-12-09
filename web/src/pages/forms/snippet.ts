import type { FieldDef } from "../../api";

/** The ALTCHA widget script. It loads on the page that embeds the form, never in this app. */
export const ALTCHA_SCRIPT = "https://cdn.jsdelivr.net/gh/altcha-org/altcha/dist/altcha.min.js";

/** A longer text value gets a textarea. */
const TEXTAREA_FROM = 200;

const escapeAttribute = (value: string) =>
  value.replace(/&/g, "&amp;").replace(/"/g, "&quot;").replace(/</g, "&lt;");
const escapeText = (value: string) =>
  value.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** The inputs of a form with no field list: the three most forms want. */
const DEFAULT_FIELDS: FieldDef[] = [
  { name: "name", label: "Name", kind: "text", required: true },
  { name: "email", label: "Email", kind: "email", required: true },
  { name: "message", label: "Message", kind: "text", required: true, max_length: 1000 },
];

function attributes(field: FieldDef): string {
  const list = [`name="${escapeAttribute(field.name)}"`];
  if (field.required) list.push("required");
  if (field.max_length && field.kind !== "number") list.push(`maxlength="${field.max_length}"`);
  return list.join(" ");
}

function inputLines(field: FieldDef): string[] {
  const label = escapeText(field.label || field.name);
  const options = field.options ?? [];
  if (field.kind === "choice" && field.multiple) {
    return [
      "  <fieldset>",
      `    <legend>${label}</legend>`,
      ...options.map(
        (option) =>
          `    <label><input type="checkbox" name="${escapeAttribute(field.name)}" value="${escapeAttribute(option)}"> ${escapeText(option)}</label>`,
      ),
      "  </fieldset>",
    ];
  }
  if (field.kind === "choice") {
    return [
      `  <label>${label}`,
      `    <select ${attributes(field)}>`,
      '      <option value="">Choose one</option>',
      ...options.map(
        (option) =>
          `      <option value="${escapeAttribute(option)}">${escapeText(option)}</option>`,
      ),
      "    </select>",
      "  </label>",
    ];
  }
  if (field.kind === "text" && (field.max_length ?? 0) >= TEXTAREA_FROM) {
    return [`  <label>${label} <textarea ${attributes(field)}></textarea></label>`];
  }
  const type = field.kind === "text" ? "text" : field.kind;
  return [`  <label>${label} <input type="${type}" ${attributes(field)}></label>`];
}

/**
 * Ready-to-paste HTML for a form: one input per defined field (three common ones when there are none), the
 * `_gotcha` honeypot, and, with a `challengeUrl`, the ALTCHA widget and its script. People never see the
 * honeypot, bots fill it, and the server stores their post as spam. The widget adds the `altcha` field the
 * server checks.
 */
export function embedSnippet(
  action: string,
  options: { fields?: readonly FieldDef[]; challengeUrl?: string } = {},
): string {
  const fields = options.fields?.length ? options.fields : DEFAULT_FIELDS;
  return [
    `<form method="post" action="${escapeAttribute(action)}">`,
    ...fields.flatMap(inputLines),
    '  <input type="text" name="_gotcha" tabindex="-1" autocomplete="off" aria-hidden="true"',
    '    style="position: absolute; left: -9999px;">',
    ...(options.challengeUrl
      ? [
          `  <altcha-widget challengeurl="${escapeAttribute(options.challengeUrl)}"></altcha-widget>`,
        ]
      : []),
    '  <button type="submit">Send</button>',
    "</form>",
    ...(options.challengeUrl
      ? [`<script async defer src="${ALTCHA_SCRIPT}" type="module"></script>`]
      : []),
    "",
  ].join("\n");
}
