import { useEffect } from 'preact/hooks';
import { lowDelayWaits } from '../lib/next-cast';
import { castsHere } from '../state/cast';
import { appCasts, castsKeepingSettings, speakerSettingsWait } from '../state/store';

/**
 * Keeps {@link castsKeepingSettings} while Settings is open (DESIGN.md §11 call 103): a cast of
 * this window keeps its low delay, and a speaker that plays, in any client's cast, the speaker
 * settings it connected with.
 * @param lowDelay - Whether a cast started now would have low delay, or null while it loads
 */
export function useCastsKeepingSettings(lowDelay: boolean | null): void {
  const waits =
    speakerSettingsWait.value ||
    (lowDelay !== null && lowDelayWaits(appCasts.value.casts, lowDelay));
  const count = waits ? castsHere.value.length : 0;
  useEffect(() => {
    castsKeepingSettings.value = count;
    return () => {
      castsKeepingSettings.value = 0;
    };
  }, [count]);
}
