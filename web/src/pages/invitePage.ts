import { ApiFailure } from "../api";

/** The words for a preview or accept that failed. The server says only "not found" for every link that can't be used. */
export function inviteProblem(error: unknown): string {
  if (error instanceof ApiFailure) {
    if (error.status === 404) {
      return "This invite link doesn't work. It may have been used, it may have expired, or an admin may have revoked it. Ask an admin for a new one.";
    }
    if (error.status === 403) {
      return "Your Google account can't join. Use an account from a domain this server allows.";
    }
    return error.message;
  }
  return "Couldn't check this invite. Try again in a minute.";
}
