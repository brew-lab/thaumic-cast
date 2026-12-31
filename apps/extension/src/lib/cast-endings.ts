/**
 * What the popup's Toast says of casts that ended.
 */

/** One ending, or several told as one, before it is translated. */
export interface Ending {
  /** Why: the string after "Cast to Kitchen ended." */
  key: string;
  /** The values that string prints, its rooms aside. */
  params?: Record<string, string | number>;
  /** The names of the rooms the casts played in. */
  rooms: string[];
  /** The names of the rooms the reason blames. */
  blamed: string[];
}

/**
 * Whether two reasons print the same values.
 * @param a - One reason's values
 * @param b - The other's
 * @returns True when each has the other's names and values
 */
function sameParams(a: Ending['params'] = {}, b: Ending['params'] = {}): boolean {
  const names = Object.keys({ ...a, ...b });
  return names.every((name) => a[name] === b[name]);
}

/**
 * Tells an ending together with one still shown, if both have the same reason: casts that end
 * together come one after the other. Otherwise the newer one takes its place.
 * @param shown - The ending still shown, if any
 * @param next - The new one
 * @returns What to show
 */
export function withEnding(shown: Ending | undefined, next: Ending): Ending {
  if (!shown || shown.key !== next.key || !sameParams(shown.params, next.params)) return next;
  return {
    ...next,
    rooms: [...new Set([...shown.rooms, ...next.rooms])],
    blamed: [...new Set([...shown.blamed, ...next.blamed])],
  };
}
