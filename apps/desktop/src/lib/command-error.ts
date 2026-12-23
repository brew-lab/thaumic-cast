/**
 * Reads the error code off a rejected command. A Tauri command rejects with
 * `{ code, message }`, which `String()` would turn into "[object Object]".
 *
 * @param e - Whatever the command rejected with
 * @returns The machine-readable code when there is one, else the value as text
 */
export function commandErrorCode(e: unknown): string {
  if (typeof e === 'object' && e !== null && 'code' in e && typeof e.code === 'string') {
    return e.code;
  }
  return String(e);
}
