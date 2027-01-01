import type { JSX } from 'preact';
import { plannedStartLevel, roomByIp } from '@thaumic-cast/protocol';
import { CastTile, castHasMaster, type GroupVolumeRoom } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import type { AppCast } from '../../lib/app-casts';
import { tileId } from '../../lib/cast-focus';
import { toggled } from '../../lib/cast-rooms';
import {
  retryRoom,
  castView,
  levelAt,
  limitNow,
  patchAdding,
  patchTile,
  playingRooms,
  removeRoom,
  roomName,
  rooms,
  setAdding,
  setCastMuted,
  setCastVolume,
  setMuted,
  setVolume,
  stopCast,
  tileOf,
  titleRooms,
  type RowFailure,
} from '../../state/cast';
import { pickRow } from './pick-row';

interface AppCastTileProps {
  /** The cast. */
  cast: AppCast;
  /** It is the only one: open, and it cannot shut. */
  lone: boolean;
  /** The words. */
  words: CastWords;
}

/**
 * One cast of an app (DESIGN.md C-casttile), from the press of Cast until it ends.
 * @param props - Component props
 * @param props.cast - The cast
 * @param props.lone - It is the only one
 * @param props.words - The words
 * @returns The tile
 */
export function AppCastTile({ cast, lone, words }: AppCastTileProps): JSX.Element {
  const { t } = words;
  const { castId } = cast;
  const { adding: addList, newest } = castView.value;
  const tile = tileOf(castId);
  const open = lone || (tile.open ?? newest === castId);

  const idAt = (ip: string): string => roomByIp(rooms.value, ip)?.id ?? '';
  const playing = playingRooms(cast);
  // One that is tried again is joining, or plays, before the command answers.
  const joinFailed = tile.joinFailed.filter(({ ip }) => !cast.rooms.includes(ip));

  const volumeOf = (ip: string): Omit<GroupVolumeRoom, 'status' | 'failure'> => ({
    room: { id: ip, name: roomName(ip) },
    volume: levelAt(ip).volume,
    muted: levelAt(ip).muted === true,
    fixed: levelAt(ip).fixed,
    onVolume: (volume) => void setVolume(ip, volume),
    onMute: (muted) => void setMuted(ip, muted),
  });
  /**
   * What a failed room's row says: the line, or the word beside its name once that is dismissed.
   * @param list - The list its failure is kept in
   * @param row - Its failure, if it has one
   * @param words - What is said of it
   * @param words.word - The word beside its name
   * @param words.lead - The line
   * @param onRetry - Tries again
   * @returns The row's part
   */
  const failedRow = (
    list: 'joinFailed' | 'stopFailed',
    row: RowFailure | undefined,
    { word, lead }: { word: string; lead: string },
    onRetry: () => Promise<void>,
  ): Pick<GroupVolumeRoom, 'status' | 'failure'> => {
    if (!row) return {};
    const dismiss = (other: RowFailure): RowFailure =>
      other.ip === row.ip ? { ...other, dismissed: true } : other;
    return {
      status: { tone: 'danger', label: word },
      failure: row.dismissed
        ? undefined
        : {
            lead,
            retry: { label: t('try_again'), onAction: onRetry },
            onDismiss: () => patchTile(castId, (now) => ({ [list]: now[list].map(dismiss) })),
          },
    };
  };
  const playingRows = playing.map((ip): GroupVolumeRoom => {
    const failed = tile.stopFailed.find((row) => row.ip === ip);
    return {
      ...volumeOf(ip),
      // The last room is taken out by Stop, also while others join or did not.
      onRemove: playing.length > 1 ? () => void removeRoom(castId, ip) : undefined,
      ...failedRow(
        'stopFailed',
        failed,
        { word: t('badge_still_playing'), lead: t('room_still_playing', { name: roomName(ip) }) },
        () => removeRoom(castId, ip),
      ),
    };
  });
  const failedRows = joinFailed.map((row): GroupVolumeRoom => ({
    ...volumeOf(row.ip),
    onRemove: () =>
      patchTile(castId, (now) => ({
        joinFailed: now.joinFailed.filter((other) => other.ip !== row.ip),
      })),
    outside: true,
    ...failedRow(
      'joinFailed',
      row,
      { word: t('badge_did_not_join'), lead: t('room_join_failed', { name: roomName(row.ip) }) },
      () => retryRoom(castId, idAt(row.ip)),
    ),
  }));
  const joiningRows = cast.joining.map((ip): GroupVolumeRoom => {
    const now = levelAt(ip).volume;
    const level = tile.joinLevels[idAt(ip)];
    return {
      room: { id: ip, name: roomName(ip) },
      muted: false,
      onVolume: () => undefined,
      onMute: () => undefined,
      joining: { level: plannedStartLevel(now, limitNow.value ?? undefined, level) },
      status: { tone: 'busy', label: t('badge_joining') },
    };
  });

  const addable =
    cast.phase === 'casting'
      ? rooms.value.filter(
          ({ ip }) => !cast.rooms.includes(ip) && !joinFailed.some((row) => row.ip === ip),
        )
      : [];
  const adding = addList?.castId === castId ? addList : null;

  return (
    <CastTile
      id={tileId(castId)}
      open={open}
      onOpenChange={
        lone
          ? undefined
          : (next) => {
              // The add list goes with the open tile, and the bar's Add with it.
              if (!next && adding) setAdding(null);
              patchTile(castId, { open: next });
            }
      }
      media={{
        kind: 'tab',
        art: cast.icon ?? undefined,
        title: cast.name,
        subtitle: titleRooms(cast).map(roomName).join(' + '),
        lowDelay: cast.lowDelay ? t('low_delay') : undefined,
        playing: cast.sounding,
      }}
      stop={{
        label: t('stop_cast'),
        name: t('stop_cast_named', { title: cast.name }),
        onStop: () => stopCast(castId),
      }}
      volume={{
        rooms: [...playingRows, ...failedRows, ...joiningRows],
        master: castHasMaster(playingRows.length, failedRows.length, joiningRows.length)
          ? {
              onVolume: (volume) => void setCastVolume(playing, volume),
              onMute: (muted) => void setCastMuted(playing, muted),
            }
          : undefined,
        expanded: tile.fold,
        onExpandedChange: (fold) => patchTile(castId, { fold }),
        add:
          addable.length > 0
            ? {
                open: adding !== null,
                onOpenChange: (next) => setAdding(next ? castId : null),
                rooms: adding
                  ? addable.map((room) =>
                      pickRow(
                        room,
                        adding.choice.includes(room.id),
                        (on) =>
                          patchAdding((now) => ({ choice: toggled(now.choice, room.id, on) })),
                        { levels: adding, patch: patchAdding },
                        words,
                      ),
                    )
                  : [],
              }
            : undefined,
        strings: words.group,
      }}
      notices={{
        items:
          cast.phase === 'casting' && !cast.heard
            ? [
                {
                  id: 'no-sound',
                  tone: 'info',
                  lead: t('cast.no_sound_lead', { app: cast.name }),
                  text: t('cast.no_sound_text'),
                },
              ]
            : [],
        openLabel: (lead) => t('notice_open_cast', { lead }),
      }}
      notes={tile.left.map(({ id, name, key }) => ({
        id: String(id),
        tone: 'info',
        lead: t('room_left_cast', { name }),
        details: { label: t('details'), content: t(key, { name }) },
        onDismiss: () =>
          patchTile(castId, ({ left }) => ({ left: left.filter((note) => note.id !== id) })),
        dismissLabel: t('dismiss'),
      }))}
    />
  );
}
