import type { JSX } from 'preact';
import type { RoomId } from '@thaumic-cast/protocol';
import { EMPTY_ROOM_SETS, setViews } from '@thaumic-cast/protocol';
import { Card, RoomPicker } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import { toggled } from '../../lib/cast-rooms';
import { castView, chosenRooms, patchCast, rooms } from '../../state/cast';
import { roomsSearched } from '../../state/store';
import styles from './Cast.module.css';
import { pickRow } from './pick-row';

const choose = (choice: RoomId[]): void => patchCast({ choice, failure: null });

/**
 * The rooms to cast to: the extension's picker, with its sets and rules (DESIGN.md P-picker).
 * @param props - Component props
 * @param props.words - The words
 * @returns The Card
 */
export function RoomsCard({ words }: { words: CastWords }): JSX.Element {
  const { t, list } = words;
  const { lastRooms, pickerFold, query } = castView.value;
  const chosen = chosenRooms.value;
  const sets = setViews({ ...EMPTY_ROOM_SETS, lastCast: lastRooms }, rooms.value, chosen);
  return (
    <Card flush>
      <div class={styles.picker} data-picker="">
        <RoomPicker
          rooms={rooms.value.map((room) =>
            pickRow(
              room,
              chosen.includes(room.id),
              (on) => choose(toggled(chosenRooms.peek(), room.id, on)),
              { levels: castView.value, patch: patchCast },
              words,
            ),
          )}
          sets={sets.map((set) => ({
            id: set.id,
            kind: set.kind,
            name: set.kind === 'last' ? t('last_cast') : t('everywhere'),
            trail: t('rooms_count', { count: set.present.length }),
            pressed: set.pressed,
            description:
              set.missing.length > 0
                ? t('set_partial', {
                    count: set.present.length,
                    missing: t('set_partial_missing', {
                      count: set.missing.length,
                      names: list(set.missing.map((ref) => ref.name)),
                    }),
                    rest: list(set.present.map((room) => room.name)),
                  })
                : undefined,
          }))}
          onSet={(id) => {
            const set = sets.find((view) => view.id === id);
            if (set) choose(set.present.map((room) => room.id));
          }}
          foldOpen={pickerFold}
          onFoldChange={(open) => patchCast({ pickerFold: open })}
          query={query}
          onQuery={(next) => patchCast({ query: next })}
          state={rooms.value.length > 0 ? 'ready' : roomsSearched.value ? 'empty' : 'loading'}
          strings={words.picker}
        />
      </div>
    </Card>
  );
}
