import { createSignal } from "solid-js";
import { confirm, type ConfirmRequest } from "./confirmStore";
import { toast } from "./toastStore";

const words = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * The state of a dialog's primary action: `working` is the label the button shows while the task runs, `error`
 * the words for a failure (the dialog stays open with what was typed). `run` resolves true when the task worked.
 */
export function createSubmit(label: string, task: () => Promise<void>) {
  const [working, setWorking] = createSignal<string | undefined>(undefined);
  const [error, setError] = createSignal<string | undefined>(undefined);
  const run = async (): Promise<boolean> => {
    if (working()) return false;
    setWorking(label);
    setError(undefined);
    try {
      await task();
      return true;
    } catch (failure) {
      setError(words(failure));
      return false;
    } finally {
      setWorking(undefined);
    }
  };
  return { working, error, run, clear: () => setError(undefined) };
}

/**
 * Asks first when `confirm` is given, runs the task, and raises a toast for the outcome: the failure titled in
 * words with the error as its body. Resolves true when the task ran and worked.
 */
export async function act(options: {
  confirm?: Omit<ConfirmRequest, "resolve">;
  /** "Couldn't delete the project": the title of a failure toast. */
  failed: string;
  success?: string;
  run: () => Promise<unknown>;
}): Promise<boolean> {
  if (options.confirm && !(await confirm(options.confirm))) return false;
  try {
    await options.run();
  } catch (error) {
    toast(options.failed, { body: words(error), tone: "error" });
    return false;
  }
  if (options.success) toast(options.success, { tone: "ok" });
  return true;
}
