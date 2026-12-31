import { useEffect, useState } from 'preact/hooks';
import type { JSX } from 'preact';
import { useTranslation } from 'react-i18next';
import { Notice } from '@thaumic-cast/ui';
import { createLogger } from '@thaumic-cast/shared';
import { appCasts, castingStreams, getSpeakerSettingsWait } from '../state/store';
import { lowDelayWaits } from '../lib/next-cast';

const log = createLogger('NextCastNotice');

/**
 * Says that the casts playing keep their settings (DESIGN.md §11 call 103).
 * @param props - Component props
 * @param props.count - How many play
 * @returns The Notice
 */
function NextCastNotice({ count }: { count: number }): JSX.Element {
  const { t } = useTranslation();
  return <Notice tone="info" text={t('next_cast_notice', { count })} />;
}

/**
 * The Notice while a cast of this window has low delay otherwise than the next one would.
 * @param props - Component props
 * @param props.next - Whether a cast started now would have low delay
 * @returns The Notice, or null
 */
export function LowDelayNotice({ next }: { next: boolean }): JSX.Element | null {
  const { casts } = appCasts.value;
  return lowDelayWaits(casts, next) ? <NextCastNotice count={casts.length} /> : null;
}

/**
 * The Notice while a speaker that plays has other speaker settings than those saved. The core
 * knows that; it is asked again when one is saved, and whenever the casts are fetched.
 * @param props - Component props
 * @param props.saved - The speaker settings as saved, always as many
 * @returns The Notice, or null
 */
export function SpeakerSettingsNotice({ saved }: { saved: unknown[] }): JSX.Element | null {
  const [waits, setWaits] = useState(false);
  const streams = castingStreams.value;
  const count = new Set(Object.values(streams)).size;
  useEffect(() => {
    if (count === 0) return;
    let live = true;
    getSpeakerSettingsWait()
      .then((wait) => live && setWaits(wait))
      .catch((error) => log.error('Failed to ask whether the speaker settings wait:', error));
    return () => {
      live = false;
    };
  }, [streams, count, ...saved]);
  return waits && count > 0 ? <NextCastNotice count={count} /> : null;
}
