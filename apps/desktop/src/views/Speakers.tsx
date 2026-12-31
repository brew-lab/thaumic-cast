import { useEffect, useState } from 'preact/hooks';
import { Link } from 'wouter-preact';
import { Trans, useTranslation } from 'react-i18next';
import {
  groups,
  transportStates,
  castingSpeakers,
  castingCasts,
  castingStreams,
  noRoomsExplained,
  fetchGroups,
  refreshTopology,
  searching,
  anythingCasting,
  showDiagnostics,
  speakerNoticeReadings,
} from '../state/store';
import { castHolding, castName } from '../lib/cast-rooms';
import { reserveMeter, roomCards } from '../lib/rooms';
import { currentReadings } from '../lib/speaker-notices';
import { castsHere } from '../state/cast';
import { ListenUrl } from '../components/ListenUrl';
import { NetworkNotice } from '../components/NetworkNotice';
import { SpeakerNotices } from '../components/SpeakerNotices';
import { StopAllDialog } from '../components/StopAllDialog';
import { Button, Card, EmptyState, MediaHeader, PageHeader, RoomCard } from '@thaumic-cast/ui';
import styles from './Speakers.module.css';

/**
 * Speakers page (DESIGN.md L-desktop, C-roomcard): one read-only RoomCard per room, casting
 * rooms first. Ask again asks the network once more; Stop all casts, shown only while
 * something casts, asks first in a Dialog.
 * @returns The rendered Speakers page
 */
export function Speakers() {
  const { t } = useTranslation();
  const [confirming, setConfirming] = useState(false);

  // The store follows the events (startRoomListener); opening the page asks once more.
  useEffect(() => {
    fetchGroups();
  }, []);

  const cards = roomCards(groups.value, castingSpeakers.value, transportStates.value);
  const readings = currentReadings(speakerNoticeReadings.value, castingStreams.value);

  return (
    <>
      <PageHeader
        title={t('nav.speakers')}
        summary={t('speakers.summary', {
          rooms: t('speakers.summary_rooms', { count: cards.length }),
          streams: t('speakers.summary_streaming', {
            count: cards.filter((c) => c.casting).length,
          }),
        })}
        actions={
          <>
            <Button
              size="md"
              icon="refresh"
              onAction={refreshTopology}
              labels={{ busy: t('speakers.scanning') }}
            >
              {t('speakers.scan')}
            </Button>
            {anythingCasting.value && (
              <Button
                size="md"
                kind="filled"
                danger
                icon="stop"
                onClick={() => setConfirming(true)}
              >
                {t('speakers.stop_all')}
              </Button>
            )}
          </>
        }
      />

      <NetworkNotice />
      <SpeakerNotices />

      {cards.length === 0 ? (
        !noRoomsExplained.value && (
          <Card>
            {searching.value ? (
              <EmptyState kind="searching" body={t('loading_speakers')} />
            ) : (
              <EmptyState
                body={`${t('speakers.none')} ${t('speakers.scan_hint')}`}
                link={
                  <Trans
                    i18nKey="speakers.manual_add_hint"
                    components={[<Link key={0} href="/settings#speakers" />]}
                  />
                }
              />
            )}
          </Card>
        )
      ) : (
        <div className={styles.grid}>
          {cards.map(({ room, model, casting, badge }) => {
            const cast = castingCasts.value[room.ip];
            const plays = casting ? castHolding(room, castsHere.value) : undefined;
            const title = castName(plays, t);
            const meter = showDiagnostics.value && casting ? reserveMeter(readings[room.ip]) : null;
            return (
              <RoomCard
                key={room.id}
                name={room.name}
                sub={
                  room.groupedWith.length > 0
                    ? t('device.grouped_with', { names: room.groupedWith.join(', ') })
                    : [model, room.ip].filter(Boolean).join(' · ')
                }
                badge={badge && { tone: badge.tone, label: t(badge.key) }}
                media={
                  title && (
                    <MediaHeader
                      kind={plays?.wholeBrowser ? 'browser' : 'tab'}
                      art={plays?.art}
                      title={title}
                      subtitle={plays?.detail}
                      // The Badge says that it casts.
                      playing={false}
                      size="md"
                    />
                  )
                }
                copy={cast && <ListenUrl cast={cast} />}
                meter={
                  meter && {
                    name: t('device.reserve'),
                    label: t('device.reserve_label', { name: room.name }),
                    value: meter.value,
                    max: meter.max,
                    low: meter.low,
                    valueText: t('device.reserve_ms', { value: meter.value }),
                  }
                }
              />
            );
          })}
        </div>
      )}

      <StopAllDialog open={confirming} onClose={() => setConfirming(false)} />
    </>
  );
}
