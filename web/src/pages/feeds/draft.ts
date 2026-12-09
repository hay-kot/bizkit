import { validSecretName } from "../secretName";
import type { Verifier, VerifierInput } from "./api";
import { type Preset, presetInfo } from "./presets";
import { verifierSecrets } from "./model";

export type Choice = Preset | "script" | "none";

/** What the person has picked for a verifier: a provider with its secret names, a script, or nothing. */
export type Draft = { choice: Choice; secrets: string[] };

export const usesSecrets = (choice: Choice) => choice !== "none" && choice !== "script";

/**
 * The secret a new provider choice starts with: the first project secret whose name begins with the provider's
 * word (STRIPE for Stripe), else one blank input. Another provider's secret never fills in.
 */
export function suggestedSecrets(choice: Choice, known: readonly string[]): string[] {
  const info = presetInfo(choice);
  if (!info) return [];
  const word = `${info.secretName.split("_")[0]}_`;
  return [known.find((name) => name.startsWith(word)) ?? ""];
}

/** The secrets after a switch to `choice`: kept when typed by hand, replaced while they are still a suggestion. */
export function secretsAfterSwitch(
  draft: Draft,
  choice: Choice,
  known: readonly string[],
): string[] {
  if (!usesSecrets(choice)) return [];
  const suggested = suggestedSecrets(draft.choice, known);
  const untouched =
    namedSecrets(draft).length === 0 ||
    (draft.secrets.length === suggested.length &&
      draft.secrets.every((name, at) => name.trim() === suggested[at]));
  return untouched ? suggestedSecrets(choice, known) : draft.secrets;
}

/** The names without blanks, in the order typed. */
export const namedSecrets = (draft: Draft) =>
  draft.secrets.map((name) => name.trim()).filter((name) => name !== "");

export function verifierInput(draft: Draft): VerifierInput {
  if (draft.choice === "none") return { kind: "none" };
  if (draft.choice === "script") return { kind: "script" };
  return { preset: draft.choice, secrets: namedSecrets(draft) };
}

/** A provider needs at least one secret; every name must follow the server's rule and appear once. */
export function draftProblem(draft: Draft): string | undefined {
  if (!usesSecrets(draft.choice)) return undefined;
  const names = namedSecrets(draft);
  if (names.length === 0) return "Name at least one secret.";
  const bad = names.find((name) => !validSecretName(name));
  if (bad)
    return `${bad} is not a valid secret name. Use letters, digits and _, starting with a letter.`;
  if (new Set(names).size !== names.length) return "Each secret is listed once.";
  return undefined;
}

/**
 * The draft a stored verifier stands for, or undefined for a hand-made config (a preset label is what makes a
 * verifier editable here).
 */
export function draftOf(verifier: Verifier): Draft | undefined {
  if (verifier.kind === "none") return { choice: "none", secrets: [] };
  if (verifier.kind === "script") return { choice: "script", secrets: [] };
  return verifier.preset
    ? { choice: verifier.preset, secrets: verifierSecrets(verifier) }
    : undefined;
}

export function sameDraft(a: Draft, b: Draft): boolean {
  if (a.choice !== b.choice) return false;
  const [left, right] = [namedSecrets(a), namedSecrets(b)];
  return left.length === right.length && left.every((name, at) => name === right[at]);
}
