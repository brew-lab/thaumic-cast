import type { JSX } from 'preact';
import { useEffect } from 'preact/hooks';
import { Button, PageHeader, SectionHeader } from '@thaumic-cast/ui';
import { AppCard } from '../components/cast/AppCard';
import { AppCastTile } from '../components/cast/AppCastTile';
import { MuteCard } from '../components/cast/MuteCard';
import { RoomsCard } from '../components/cast/RoomsCard';
import { NetworkNotice } from '../components/NetworkNotice';
import { SpeakerNotices } from '../components/SpeakerNotices';
import { useCastWords } from '../hooks/useCastWords';
import { askFocus } from '../lib/cast-focus';
import { pickerShown, rooms } from '../state/cast';
import {
  appCasts,
  networkHealth,
  noRoomsExplained,
  refreshTopology,
  roomsSearched,
} from '../state/store';

/**
 * The Cast page (DESIGN.md L-desktop), where this computer's apps can be cast: the casts under
 * "Casting now", then the picker (an app and the rooms) with none, or once "Cast another app" is
 * pressed, then the mute. Its action is in the window's bar (CastPageBar).
 * @returns The page
 */
export function Cast(): JSX.Element {
  const words = useCastWords();
  const { t } = words;
  const { casts } = appCasts.value;
  const noRooms = rooms.value.length === 0 && roomsSearched.value;

  // What was asked for here is not for the next time the page opens.
  useEffect(() => () => askFocus(null), []);

  return (
    <>
      <PageHeader
        title={t('start_casting')}
        actions={
          (noRooms || networkHealth.value.health === 'degraded') && (
            <Button
              size="md"
              icon="refresh"
              onAction={refreshTopology}
              labels={{ busy: t('speakers.scanning') }}
            >
              {t('speakers.scan')}
            </Button>
          )
        }
      />
      <NetworkNotice />
      <SpeakerNotices />
      {casts.length > 0 && <SectionHeader kind="live" level={2} title={t('active_casts')} />}
      {casts.map((cast) => (
        <AppCastTile key={cast.castId} cast={cast} lone={casts.length === 1} words={words} />
      ))}
      {pickerShown.value && (
        <>
          <AppCard words={words} />
          {!(rooms.value.length === 0 && noRoomsExplained.value) && <RoomsCard words={words} />}
        </>
      )}
      <MuteCard words={words} />
    </>
  );
}
