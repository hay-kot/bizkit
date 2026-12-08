const NAME = /^[A-Za-z][A-Za-z0-9_]{0,63}$/;

/** The server's rule for a secret name: 1 to 64 characters of A-Z, 0-9 and `_`, starting with a letter. */
export const validSecretName = (name: string) => NAME.test(name);

/** A secret value is 1 byte to 4 KiB. */
export function validSecretValue(value: string): boolean {
  const bytes = new TextEncoder().encode(value).length;
  return bytes >= 1 && bytes <= 4096;
}
