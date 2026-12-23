import type { JSX } from 'preact';
import type { RoomId } from '@thaumic-cast/protocol';
import { Button, CastBar } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import { ANOTHER_ID } from '../../lib/cast-focus';
import { roomsLine } from '../../lib/cast-rooms';
import { joinSentences } from '../../lib/words';
import {
  addChosen,
  appProblem,
  appToCast,
  cancelPicker,
  castView,
  chosenRooms,
  openPicker,
  patchCast,
  roomsNow,
  setAdding,
  startCast,
} from '../../state/cast';
import { appCasts } from '../../state/store';

/**
 * The rooms of a cast, always named because their list may be out of view, and what it does.
 * @param ids - The rooms
 * @param words - The words
 * @returns The line
 */
function lineFor(ids: readonly RoomId[], words: CastWords): string {
  const { t, say, list } = words;
  const { rooms, effects } = roomsLine(ids, roomsNow.value, list);
  const lead = rooms === 'everywhere' ? t('everywhere') : list(rooms);
  const sentences = [...(lead ? [lead] : []), ...effects.map(say)];
  return sentences.length === 1 && lead ? `${lead}.` : joinSentences(sentences);
}

/**
 * The line above Cast in the picker, and whether Cast can be pressed: the app is asked for first.
 * @param words - The words
 * @returns The line, if there is one, and whether Cast is ready
 */
function castLine(words: CastWords): { line?: string; ready: boolean } {
  const { t } = words;
  const problem = appProblem.value;
  // With no rooms, or no list of apps, the page has said why.
  if (roomsNow.value.rooms.length === 0 || problem === 'asking' || problem === 'failed') {
    return { ready: false };
  }
  if (!appToCast.value || problem) return { line: t('cast.line_choose_app'), ready: false };
  if (chosenRooms.value.length === 0) {
    return { line: t('error_no_speakers_selected'), ready: false };
  }
  return { line: lineFor(chosenRooms.value, words), ready: true };
}

interface CastPageBarProps {
  /** Its one job now. */
  job: 'cast' | 'add' | 'another';
  /** The words. */
  words: CastWords;
}

/**
 * The bar pinned under the Cast page (DESIGN.md L-desktop `bar`), one job at a time: Cast,
 * "Cast another app", or Add for a tile's "Add a room".
 * @param props - Component props
 * @param props.job - Its job
 * @param props.words - The words
 * @returns The bar's content
 */
export function CastPageBar({ job, words }: CastPageBarProps): JSX.Element {
  const { t, say } = words;
  const { adding, failure } = castView.value;
  const { casts } = appCasts.value;
  if (job === 'another') {
    return (
      <Button
        key="another"
        id={ANOTHER_ID}
        kind="tonal"
        size="md"
        icon="plus"
        fullWidth
        onClick={openPicker}
      >
        {t('cast.another')}
      </Button>
    );
  }
  const common = {
    busyLabel: t('starting'),
    onCast: startCast,
    dismissLabel: t('dismiss'),
  };
  if (job === 'add' && adding) {
    const cast = casts.find((c) => c.castId === adding.castId);
    const count = adding.choice.length;
    const label = count > 0 ? t('add_n_rooms', { count }) : t('add_room');
    return (
      <CastBar
        {...common}
        key="add"
        mode="add"
        label={label}
        lines={count > 0 ? [lineFor(adding.choice, words)] : []}
        disabled={count === 0}
        add={{
          label,
          name: count > 0 && cast ? t('add_n_rooms_to', { count, title: cast.name }) : label,
          busyLabel: t('starting'),
          cancelLabel: t('cancel'),
          onCancel: () => setAdding(null),
          onAdd: addChosen,
        }}
      />
    );
  }
  const count = chosenRooms.value.length;
  const label = count > 0 ? t('cast_to_n_rooms', { count }) : t('start_casting');
  const { line, ready } = castLine(words);
  // Under running casts the picker can be put away, so the bar has Cancel too.
  const under = casts.length > 0;
  return (
    <CastBar
      {...common}
      key={under ? 'picker' : 'cast'}
      mode={under ? 'add' : 'cast'}
      label={label}
      lines={line ? [line] : []}
      disabled={!ready}
      failure={
        failure
          ? {
              lead: say(failure.lead),
              text: failure.text && say(failure.text),
              onDismiss: () => patchCast({ failure: null }),
            }
          : undefined
      }
      add={{
        label,
        name: label,
        busyLabel: t('starting'),
        cancelLabel: t('cancel'),
        onCancel: cancelPicker,
        onAdd: startCast,
      }}
    />
  );
}
