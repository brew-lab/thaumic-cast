/**
 * Next cast
 *
 * Whether a running cast keeps low delay as it was when the setting has changed since, so that
 * Settings can say so (DESIGN.md §11 call 103).
 */

import type { AppCast } from './app-casts';

/**
 * Whether a change of low delay waits for the next cast.
 * @param casts - This window's casts
 * @param next - Whether a cast started now would have low delay
 * @returns True when a running cast has it otherwise
 */
export function lowDelayWaits(
  casts: readonly Pick<AppCast, 'phase' | 'streamId' | 'lowDelay'>[],
  next: boolean,
): boolean {
  return casts.some(
    (cast) => cast.streamId !== null && cast.phase !== 'stopping' && cast.lowDelay !== next,
  );
}
