import type { JSX } from 'preact';
import type { RoomId } from '@thaumic-cast/protocol';
import { Button, CastBar } from '@thaumic-cast/ui';
import type { CastWords } from '../../hooks/useCastWords';
import { ANOTHER_ID } from '../../lib/cast-focus';
import { roomsLine } from '../../lib/cast-rooms';
import {
  addChosen,
  appProblem,
  appToCast,
  cancelPicker,
  castView,
  chooseLowDelay,
  chosenRooms,
  lowDelayOffered,
  nextLowDelay,
  openPicker,
  patchCast,
  roomsNow,
  setAdding,
  startCast,
} from '../../state/cast';
import { appCasts } from '../../state/store';

/**
 * What a cast to rooms does, for the line above Cast and Add.
 * @param ids - The rooms
 * @param words - The words
 * @param withLowDelay - The cast is to have low delay
 * @returns The line's sentences
 */
const linesFor = (ids: readonly RoomId[], words: CastWords, withLowDelay = false): string[] =>
  roomsLine(ids, roomsNow.value, words.list, withLowDelay).map(words.say);

/**
 * The line above Cast in the picker, and whether Cast can be pressed: the app is asked for first.
 * @param words - The words
 * @returns The line's sentences, if there are any, and whether Cast is ready
 */
function castLine(words: CastWords): { lines: string[]; ready: boolean } {
  const { t } = words;
  const problem = appProblem.value;
  // With no rooms, or no list of apps, the page has said why.
  if (roomsNow.value.rooms.length === 0 || problem === 'asking' || problem === 'failed') {
    return { lines: [], ready: false };
  }
  if (!appToCast.value || problem) return { lines: [t('cast.line_choose_app')], ready: false };
  if (chosenRooms.value.length === 0) {
    return { lines: [t('error_no_speakers_selected')], ready: false };
  }
  return { lines: linesFor(chosenRooms.value, words, nextLowDelay.value), ready: true };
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
    dismissLabel: t('dismiss'),
    failure: failure
      ? {
          lead: say(failure.lead),
          text: failure.text && say(failure.text),
          onDismiss: () => patchCast({ failure: null }),
        }
      : undefined,
  };
  if (job === 'add' && adding) {
    const cast = casts.find((c) => c.castId === adding.castId);
    const count = adding.choice.length;
    return (
      <CastBar
        {...common}
        key="add"
        label={count > 0 ? t('add_n_rooms', { count }) : t('add_room')}
        name={count > 0 && cast ? t('add_n_rooms_to', { count, title: cast.name }) : undefined}
        lines={linesFor(adding.choice, words)}
        disabled={count === 0}
        cancel={{ label: t('cancel'), onCancel: () => setAdding(null) }}
        onAction={addChosen}
      />
    );
  }
  const count = chosenRooms.value.length;
  const { lines, ready } = castLine(words);
  const checked = nextLowDelay.value;
  return (
    <CastBar
      {...common}
      key="cast"
      label={count > 0 ? t('cast_to_n_rooms', { count }) : t('start_casting')}
      lines={lines}
      disabled={!ready}
      // Under running casts the picker can be put away.
      cancel={casts.length > 0 ? { label: t('cancel'), onCancel: cancelPicker } : undefined}
      choice={
        lowDelayOffered.value
          ? {
              label: t('low_delay'),
              lead: t(checked ? 'low_delay_on' : 'low_delay_off'),
              text: t(checked ? 'low_delay_on_hint' : 'low_delay_off_hint'),
              checked,
              onChange: chooseLowDelay,
            }
          : undefined
      }
      onAction={startCast}
    />
  );
}
