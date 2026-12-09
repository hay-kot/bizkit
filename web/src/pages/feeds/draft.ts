import { validSecretName } from "../secretName";
import type { Verifier, VerifierInput } from "./api";
import type { Preset } from "./presets";
import { verifierSecrets } from "./model";

export type Choice = Preset | "script" | "none";

/** What the person has picked for a verifier: a provider with its secret names, a script, or nothing. */
export type Draft = { choice: Choice; secrets: string[] };

export const usesSecrets = (choice: Choice) => choice !== "none" && choice !== "script";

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
