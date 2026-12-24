import { useTranslation } from 'react-i18next';
import { CopyField } from '@thaumic-cast/ui';
import { createLogger } from '@thaumic-cast/shared';
import { fetchStats, platform, stats } from '../state/store';
import { listenUrl, type SpeakerCast } from '../lib/listen-url';

const log = createLogger('ListenUrl');

interface ListenUrlProps {
  /** The cast the card's speaker is playing. */
  cast: SpeakerCast;
}

/**
 * Builds the cast's URL from the companion's address as it is now, refreshing
 * it first so a changed IP is picked up, and falling back to the last known
 * address if that fails.
 * @param cast - The cast to build the URL for
 * @returns The URL
 * @throws {Error} If the address or port is not known
 */
async function freshListenUrl(cast: SpeakerCast): Promise<string> {
  try {
    await fetchStats();
  } catch (error) {
    log.warn('Could not refresh the address; using the last one known:', error);
  }
  const current = stats.value;
  const url = current ? listenUrl(current.localIp, current.port, cast) : null;
  if (!url) throw new Error('The address or port is not known');
  return url;
}

/**
 * The "Copy URL" control on a casting speaker's card (DESIGN.md M-copy, P-copy):
 * copies the URL a player such as VLC or a browser can open to hear the cast,
 * with a short note on what it is. The URL is worked out at the click, from a
 * refreshed address, and the clipboard write starts inside the click. If the
 * clipboard refuses, the URL is shown selected in a field for copying by hand.
 * "Copied" holds until the cast changes or the action is pressed again.
 * @param props - Component props
 * @param props.cast - The cast the card's speaker is playing
 * @returns The rendered control
 */
export function ListenUrl({ cast }: ListenUrlProps) {
  const { t } = useTranslation();
  // An unknown platform counts, so the echo note is never wrongly left out.
  const mayCaptureBrowserWide = platform.value === 'windows' || platform.value === 'unknown';
  return (
    <CopyField
      getValue={() => freshListenUrl(cast)}
      action={t('device.listen_url_copy')}
      done={t('device.listen_url_copied')}
      refusedNote={t('device.listen_url_copy_failed')}
      unavailableNote={t('device.listen_url_unavailable')}
      reveal="onRefusal"
      resetKey={`${cast.streamId}:${cast.codec}`}
      help={
        <>
          <p>{t('device.listen_url_hint')}</p>
          {/* Browser-wide capture is Windows-only and always casts PCM. */}
          {cast.codec === 'pcm' && mayCaptureBrowserWide && <p>{t('device.listen_url_echo')}</p>}
        </>
      }
    />
  );
}
