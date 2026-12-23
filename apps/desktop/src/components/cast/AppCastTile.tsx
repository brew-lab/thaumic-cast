import type { JSX } from 'preact';
import { plannedStartLevel } from '@thaumic-cast/protocol';
import { CastTile, castHasMaster, type GroupVolumeRoom } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import type { AppCast } from '../../lib/app-casts';
import { tileId } from '../../lib/cast-focus';
import { toggled } from '../../lib/cast-rooms';
import {
  addRooms,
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

const dismissed = (list: readonly RowFailure[], ip: string): RowFailure[] =>
  list.map((row) => (row.ip === ip ? { ...row, dismissed: true } : row));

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

  const idAt = (ip: string): string => rooms.value.find((room) => room.ip === ip)?.id ?? '';
  // Until the cast plays, all its rooms are on their way in.
  const joining = tile.played
    ? tile.joining
    : cast.rooms.map((ip) => ({ ip, level: tile.levels[idAt(ip)] }));
  const elsewhere = [...joining, ...tile.joinFailed].map((room) => room.ip);
  const playing = playingRooms(cast);

  const volumeOf = (ip: string): Omit<GroupVolumeRoom, 'badge' | 'failure'> => ({
    room: { id: ip, name: roomName(ip) },
    volume: levelAt(ip).volume,
    muted: levelAt(ip).muted === true,
    fixed: levelAt(ip).fixed,
    onVolume: (volume) => void setVolume(ip, volume),
    onMute: (muted) => void setMuted(ip, muted),
  });
  const playingRows = playing.map((ip): GroupVolumeRoom => {
    const failed = tile.stopFailed.find((row) => row.ip === ip);
    return {
      ...volumeOf(ip),
      // The last room is taken out by Stop, also while others join or did not.
      onRemove: playing.length > 1 ? () => void removeRoom(castId, ip) : undefined,
      badge: failed ? { tone: 'danger', label: t('badge_still_playing') } : undefined,
      failure:
        failed && !failed.dismissed
          ? {
              lead: t('room_still_playing', { name: roomName(ip) }),
              retry: { label: t('try_again'), onAction: () => removeRoom(castId, ip) },
              onDismiss: () =>
                patchTile(castId, ({ stopFailed }) => ({ stopFailed: dismissed(stopFailed, ip) })),
            }
          : undefined,
    };
  });
  const failedRows = tile.joinFailed.map(
    (row): GroupVolumeRoom => ({
      ...volumeOf(row.ip),
      onRemove: () =>
        patchTile(castId, ({ joinFailed }) => ({
          joinFailed: joinFailed.filter((other) => other.ip !== row.ip),
        })),
      outside: true,
      badge: { tone: 'danger', label: t('badge_did_not_join') },
      failure: row.dismissed
        ? undefined
        : {
            lead: t('room_join_failed', { name: roomName(row.ip) }),
            retry: {
              label: t('try_again'),
              onAction: () => addRooms(castId, [idAt(row.ip)], {}),
            },
            onDismiss: () =>
              patchTile(castId, ({ joinFailed }) => ({
                joinFailed: dismissed(joinFailed, row.ip),
              })),
          },
    }),
  );
  const joiningRows = joining.map(({ ip, level }): GroupVolumeRoom => {
    const now = levelAt(ip).volume;
    return {
      room: { id: ip, name: roomName(ip) },
      muted: false,
      onVolume: () => undefined,
      onMute: () => undefined,
      joining: { level: plannedStartLevel(now, limitNow.value ?? undefined, level) },
      badge: { tone: 'busy', label: t('badge_joining') },
    };
  });

  const addable =
    cast.phase === 'casting'
      ? rooms.value.filter(({ ip }) => !cast.rooms.includes(ip) && !elsewhere.includes(ip))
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
