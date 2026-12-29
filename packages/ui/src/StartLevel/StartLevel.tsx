import type { JSX } from 'preact';
import { useId, useLayoutEffect, useRef } from 'preact/hooks';
import { plannedStartLevel } from '@thaumic-cast/protocol';
import { IconButton } from '../IconButton';
import { Slider } from '../Slider';
import { dataAttributes, type DataAttributes } from '../utils/cx';
import { startValueText, type StartLevelLevel, type StartLevelStrings } from './start';
import styles from './StartLevel.module.css';

/** Props for {@link StartLevel}. */
export interface StartLevelProps extends Omit<StartLevelLevel, 'fixed'>, DataAttributes {
  /** The room's name: it names the arrow and the slider. */
  roomName: string;
  /** "Start no louder than", on at 30 by default; null when it is off. */
  limit: number | null;
  /** The slider is open. */
  open: boolean;
  /** Called with the new state when the arrow is pressed. */
  onOpenChange: (open: boolean) => void;
  /** Called as the level is set by hand; it is pending until Cast. */
  onSet: (level: number) => void;
  /** The words, from the app's locale. */
  strings: StartLevelStrings;
}

/**
 * The control for the level a chosen room starts at (DESIGN.md M-startlevel, P-start): an
 * arrow that opens a Slider in place, with its value beside it and a tick where the room is
 * now. It is pending: nothing is sent to the speaker before Cast. The row says both levels, so
 * there is no caption here. While the level is not known the slider starts at the limit; with
 * the limit off it has no level to start from, so it waits, inert, for the room's own. A fixed
 * output has no start level: do not draw one.
 *
 * It renders two parts in its parent's grid, the arrow (`grid-area: arrow`) and the slider's
 * line (`grid-area: line`), so a RoomRow places them at the row's end and under the name.
 * @param props - Component props
 * @param props.roomName - The room's name
 * @param props.now - The room's level now, if known
 * @param props.set - A level set by hand
 * @param props.limit - The start limit, or null
 * @param props.open - The slider is open
 * @param props.onOpenChange - Opens or shuts the slider
 * @param props.onSet - Sets the level by hand
 * @param props.strings - The words
 * @returns The arrow, and the slider while it is open
 */
export function StartLevel({
  roomName,
  now,
  set,
  limit,
  open,
  onOpenChange,
  onSet,
  strings,
  ...rest
}: StartLevelProps): JSX.Element {
  const lineId = useId();
  const lineRef = useRef<HTMLSpanElement>(null);
  const wasOpen = useRef(open);
  // The slider opens under the row, which near the end of a list is under the bar.
  useLayoutEffect(() => {
    if (open && !wasOpen.current) lineRef.current?.scrollIntoView({ block: 'nearest' });
    wasOpen.current = open;
  }, [open]);
  const label = strings.label(roomName);
  const said = startValueText({ now, set }, limit, strings);
  return (
    <>
      <span class={styles.arrow}>
        <IconButton
          glyph="chevron-down"
          size="sm"
          label={label}
          expanded={open}
          aria-controls={open ? lineId : undefined}
          onPress={() => onOpenChange(!open)}
          {...dataAttributes(rest)}
        />
      </span>
      {open && (
        <span ref={lineRef} id={lineId} class={styles.line}>
          <Slider
            label={label}
            value={plannedStartLevel(now, limit ?? undefined, set) ?? limit ?? undefined}
            mark={now}
            readout={3}
            valueText={() => said}
            unknownText={said}
            onChange={onSet}
          />
        </span>
      )}
    </>
  );
}
