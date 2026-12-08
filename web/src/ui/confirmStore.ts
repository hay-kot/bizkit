import { createSignal } from "solid-js";

export type ConfirmRequest = {
  title: string;
  body: string;
  /** The primary button: the verb, such as "Delete project". */
  action: string;
  danger?: boolean;
  resolve: (yes: boolean) => void;
};

const [pending, setPending] = createSignal<ConfirmRequest | undefined>(undefined);

export { pending as pendingConfirm };

/** Asks a short question in a narrow dialog. Resolves true on the primary, false on Cancel, Esc or a click outside. */
export function confirm(question: Omit<ConfirmRequest, "resolve">): Promise<boolean> {
  return new Promise((resolve) => {
    setPending({
      ...question,
      resolve: (yes) => {
        setPending(undefined);
        resolve(yes);
      },
    });
  });
}
