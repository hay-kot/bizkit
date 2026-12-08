/** What the sign-in page says for the `?error=` the server's callback redirects with. */
const MESSAGES: Record<string, string> = {
  not_allowed:
    "That Google account can't sign in here. Use your work account, or ask an admin to allow your domain.",
  expired: "That sign-in took too long or was already used. Start again.",
  failed: "Google sign-in failed. Try again.",
  unavailable: "Sign-in isn't available right now. Try again in a minute.",
};

/** The words for an error code, or undefined for no error. An unknown code reads as a failure. */
export function signInMessage(code: string | null): string | undefined {
  if (!code) return undefined;
  return MESSAGES[code] ?? MESSAGES["failed"];
}
