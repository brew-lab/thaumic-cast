import type { ComponentChildren, JSX } from 'preact';
import { useEffect } from 'preact/hooks';
import { useAnnouncer } from '../Announcer';
import { Artwork } from '../Artwork';
import { Badge, type BadgeTone } from '../Badge';
import type { ActionLabels } from '../Button/action';
import { Checkbox } from '../Checkbox';
import { Clacks } from '../Clacks';
import { Icon } from '../Icon';
import { IconButton } from '../IconButton';
import { NoticeLine } from '../NoticeLine';
import { StartLevel } from '../StartLevel';
import { levelWords, type StartLevelLevel, type StartLevelStrings } from '../StartLevel/start';
import { cx, dataAttributes, type DataAttributes } from '../utils/cx';
import { VolumeLine, type VolumeLineStrings } from './VolumeLine';
import styles from './RoomRow.module.css';

/** A Badge on a `list` row: a status word, never colour alone. */
export interface RoomBadge {
  /** The tone: casting, neutral, warning, danger or busy. */
  tone: BadgeTone;
  /** The word: "Casting", "No answer". */
  label: string;
}

/**
 * What has a room before Cast: one of the user's own casts, with its title when there is one, or
 * anything else (another client's cast, music from anywhere).
 */
export type RoomUse = { by: 'cast'; title?: string } | { by: 'other' };

/**
 * What a room in a running cast is doing, as a plain word on its row: its ink helps, the word
 * says it.
 */
export interface RoomStatus {
  /** warning: a condition; danger: a failure; busy: joining (the quiet ink, with the Clacks). */
  tone: 'warning' | 'danger' | 'busy';
  /** The word: "May cut out", "Did not join", "Joining…". */
  label: string;
}

/** A room as a row shows it. */
export interface RoomRef {
  /** The room's id (its player UUID). */
  id: string;
  /** The room's name. */
  name: string;
}

/** The words a pick row needs, beyond its level's. */
export interface RoomRowPickStrings extends StartLevelStrings {
  /** `speaker_availability_casting_lead`: "Casting:", before the title of the cast. */
  castingLead: string;
  /** `speaker_availability_casting`: "Casting", for a cast with no title. */
  casting: string;
  /** `speaker_availability_in_use`: "In use", for anything else. */
  inUse: string;
}

/** Props for RoomRow `pick`: choosing rooms before Cast (or in the add list). */
export interface RoomRowPickProps extends DataAttributes {
  /** pick: the row is one checkbox; its label holds the room's lines. */
  mode: 'pick';
  /** The room. */
  room: RoomRef;
  /**
   * "Grouped with Patio", for a room in a Sonos group: heard after the rest, never drawn. The
   * row leaves it out for a room in a cast, whose group is the cast's own rooms.
   */
  grouped?: string;
  /** What has the room now; nothing when it is free, or that is not known. */
  use?: RoomUse;
  /** What is known about the room's level (P-start). */
  level: StartLevelLevel;
  /** "Start no louder than", or null when it is off. */
  limit: number | null;
  /** Chosen. */
  checked: boolean;
  /** Called with the new choice. */
  onCheckedChange: (checked: boolean) => void;
  /** The start-level slider is open (a chosen room only). */
  startOpen?: boolean;
  /** Opens or shuts the slider. */
  onStartOpenChange?: (open: boolean) => void;
  /** Sets the start level by hand, for this cast only. */
  onStartSet?: (level: number) => void;
  /** The words. */
  strings: RoomRowPickStrings;
  /** Its place in the list (1 for the first), for the entrance stagger on the floors. */
  index?: number;
}

/** A failure on a cast row: did not join, or still playing after Remove. */
export interface RoomFailure {
  /** The row line's lead: "Bedroom did not join", "Study is still playing". */
  lead: string;
  /** Try again: busy while it runs. */
  retry: {
    /** "Try again". */
    label: string;
    /** Runs it again. */
    onAction: () => Promise<unknown>;
    /** Its busy and failed words. */
    labels?: ActionLabels;
  };
  /** Dismisses the line; the row's status then says it. */
  onDismiss: () => void;
}

/** The words a cast row needs, beyond its volume line's. */
export interface RoomRowCastStrings extends VolumeLineStrings {
  /** `remove_speaker`: "Remove {{name}}". */
  remove: (name: string) => string;
  /** `room_joining`: "{{name}} is joining…", the row's name while joining, said once. */
  joining: (name: string) => string;
  /** `dismiss`: the row line's X. */
  dismiss: string;
}

/** Props for RoomRow `cast`: a room in a running cast. */
export interface RoomRowCastProps {
  /** cast: name and status; mute, Slider, value and Remove. */
  mode: 'cast';
  /** The room. */
  room: RoomRef;
  /** Its level, or undefined while not known. */
  volume?: number;
  /** Muted. */
  muted: boolean;
  /** A fixed output. */
  fixed?: boolean;
  /** Sets the level. */
  onVolume: (volume: number) => void;
  /** Mutes or unmutes. */
  onMute: (muted: boolean) => void;
  /** Shows Remove: false for the last room, which Stop ends. */
  removable: boolean;
  /**
   * Keep the Remove slot, empty, when there is no Remove, so the row lines up with the rows
   * beside it (the default). False for a cast's only room: it has nothing to line up with and
   * never has Remove, so its line runs the full width.
   */
  aligned?: boolean;
  /** Removes the room from the cast. */
  onRemove?: () => void;
  /**
   * Joining: the row is inert at the level it joins at ("…" while that is not known), its
   * mute and slider drawn disabled and no Remove, until the room plays. Pair it with a busy
   * status ("Joining…").
   */
  joining?: { level?: number };
  /**
   * A condition (May cut out), joining, or a failure (Did not join, Still playing). While
   * `failure` shows its line, which says it in full, the word is not drawn.
   */
  status?: RoomStatus;
  /** A failure: a danger row line with Try again and X, after the row. */
  failure?: RoomFailure;
  /** The words. */
  strings: RoomRowCastStrings;
  /** Its place in the list (1 for the first), for the entrance stagger on the floors. */
  index?: number;
}

/** Props for RoomRow `list`: read only (onboarding, the desktop). */
export interface RoomRowListProps {
  /** list: a disc, the name, a sub line and a Badge; nothing is focusable. */
  mode: 'list';
  /** The room. */
  room: RoomRef;
  /** A sub line under the name. */
  sub?: string;
  /** A Badge at the end. */
  badge?: RoomBadge;
}

/** Props for {@link RoomRow}. */
export type RoomRowProps = RoomRowPickProps | RoomRowCastProps | RoomRowListProps;

/**
 * One row per room (DESIGN.md M-roomrow). A home theatre, a stereo pair or a zone is one
 * room. Three modes and no others: `pick` (a checkbox row, with StartLevel outside its label
 * once chosen), `cast` (a room in a running cast: its volume line, Remove, and a row line on
 * failure) and `list` (read only, inside a {@link RoomList}). A chosen row never reshapes or
 * tints; a `pick` row takes the bevel on focus and press, as its Checkbox does.
 *
 * What changes by itself (a status, a level) has a place that is always there, so a row's
 * height comes only from the room's name, the width and the text size.
 * @param props - Component props: `mode` picks the kind
 * @returns The row
 */
export function RoomRow(props: RoomRowProps): JSX.Element {
  if (props.mode === 'pick') return <PickRow {...props} />;
  if (props.mode === 'cast') return <CastRow {...props} />;
  return <ListRow {...props} />;
}

/**
 * The status's place on a row, kept whether or not there is anything to say.
 * @param props - Component props
 * @param props.tone - The word's ink; `casting` is the primary
 * @param props.label - The word, if any
 * @param props.title - What is cast there, after the word in the quiet ink; cut to the line
 * @returns The place, with the word in it
 */
function StatusPlace({
  tone,
  label,
  title,
}: {
  tone?: RoomStatus['tone'] | 'casting';
  label?: string;
  title?: string;
}): JSX.Element {
  return (
    <span
      class={cx(styles.status, tone && styles[tone])}
      data-tone={tone === 'warning' || tone === 'danger' ? tone : undefined}
    >
      {tone === 'busy' && <Clacks size="sm" />}
      {label && <span class={styles.word}>{label}</span>}
      {title && ` ${title}`}
    </span>
  );
}

/**
 * A level as a row draws it: the level now, then where the cast starts the room when that is
 * another level ("41 → 30").
 * @param props - Component props
 * @param props.now - The level now, "…" or "Fixed"
 * @param props.start - The start, when it differs
 * @param props.class - A class of its own
 * @returns The level
 */
function Level(props: { now: string; start?: string; class?: string }): JSX.Element {
  return (
    <span class={props.class}>
      {props.now}
      {props.start && (
        <>
          {' → '}
          <b class={styles.start}>{props.start}</b>
        </>
      )}
    </span>
  );
}

/**
 * A row in the picker: the Checkbox atom, whose label is the room's name over one line of
 * what it is doing now (its level, then its status), with the start level's arrow at its end.
 * @param props - The pick props
 * @returns The row
 */
function PickRow(props: RoomRowPickProps): JSX.Element {
  const {
    room,
    grouped,
    use,
    level,
    limit,
    checked,
    onCheckedChange,
    startOpen = false,
    onStartOpenChange,
    onStartSet,
    strings,
    index,
    ...rest
  } = props;
  const words = levelWords(level, limit, checked, strings);
  return (
    <div
      class={styles.pick}
      data-room={room.id}
      style={index === undefined ? undefined : { '--i': index }}
    >
      <Checkbox
        checked={checked}
        onChange={onCheckedChange}
        {...dataAttributes(rest)}
        label={
          <span class={styles.lines}>
            <span class={styles.name}>{room.name}</span>
            <span class={styles.now}>
              <span class={styles.volume} aria-hidden="true">
                <Icon glyph="volume" />
                <span class={styles.level}>
                  {/* The widest level there is, unseen: it keeps the status in its column. */}
                  <Level now="100" start="100" class={styles.widest} />
                  <Level now={words.now} start={words.start} />
                </span>
              </span>
              <span class="visually-hidden">
                , {words.spoken}
                {use && ', '}
              </span>
              {use?.by === 'cast' ? (
                <StatusPlace
                  tone="casting"
                  label={use.title ? strings.castingLead : strings.casting}
                  title={use.title}
                />
              ) : (
                <StatusPlace tone={use && 'warning'} label={use && strings.inUse} />
              )}
              {grouped && use?.by !== 'cast' && <span class="visually-hidden">, {grouped}</span>}
            </span>
          </span>
        }
      />
      {checked && !level.fixed && (
        <StartLevel
          roomName={room.name}
          now={level.now}
          set={level.set}
          limit={limit}
          open={startOpen}
          onOpenChange={(open) => onStartOpenChange?.(open)}
          onSet={(value) => onStartSet?.(value)}
          strings={strings}
        />
      )}
    </div>
  );
}

/**
 * A room in a running cast: its name and status, then its volume line and Remove.
 * @param props - The cast props
 * @returns The row, and its row line on failure
 */
function CastRow(props: RoomRowCastProps): JSX.Element {
  const {
    room,
    volume,
    muted,
    fixed,
    onVolume,
    onMute,
    removable,
    onRemove,
    aligned = true,
    joining,
    status,
    failure,
    strings,
    index,
  } = props;
  const { say } = useAnnouncer();
  const isJoining = joining !== undefined;
  const name = isJoining ? strings.joining(room.name) : room.name;
  useEffect(() => {
    if (isJoining) say(strings.joining(room.name));
  }, [isJoining, room.name]);

  return (
    <div
      class={styles.cast}
      data-room={room.id}
      style={index === undefined ? undefined : { '--i': index }}
    >
      <div
        class={styles.castRow}
        role="group"
        aria-label={name}
        aria-busy={isJoining ? 'true' : undefined}
      >
        <div class={styles.head}>
          <span class={styles.name}>{room.name}</span>
          <StatusPlace {...(failure ? undefined : status)} />
        </div>
        <div class={styles.body} inert={isJoining || undefined}>
          <VolumeLine
            name={room.name}
            volume={isJoining ? joining.level : volume}
            muted={muted}
            fixed={fixed}
            onVolume={onVolume}
            onMute={onMute}
            disabled={isJoining}
            strings={strings}
            // The Remove slot is kept beside other rows, so every row's Slider lines up.
            slot={aligned}
            trailing={
              removable && onRemove && !isJoining ? (
                <IconButton glyph="stop" label={strings.remove(room.name)} onPress={onRemove} />
              ) : undefined
            }
          />
        </div>
      </div>
      {failure && (
        <NoticeLine
          tone="danger"
          lead={failure.lead}
          action={{
            label: failure.retry.label,
            onAction: failure.retry.onAction,
            labels: failure.retry.labels,
          }}
          onDismiss={failure.onDismiss}
          dismissLabel={strings.dismiss}
          urgent
        />
      )}
    </div>
  );
}

/**
 * A read-only row: a disc, the name over a sub line, and a Badge.
 * @param props - The list props
 * @returns The list item
 */
function ListRow(props: RoomRowListProps): JSX.Element {
  const { room, sub, badge } = props;
  return (
    <li class={styles.list} data-room={room.id}>
      <Artwork kind="disc" size="md" glyph="speaker" />
      <span class={styles.listText}>
        <span class={styles.listName}>{room.name}</span>
        {sub && <span class={styles.listSub}>{sub}</span>}
      </span>
      {badge && <Badge tone={badge.tone} label={badge.label} />}
    </li>
  );
}

/** Props for {@link RoomList}. */
export interface RoomListProps {
  /** The list's accessible name: "Rooms that answered". */
  label: string;
  /** The `list` rows. */
  children: ComponentChildren;
}

/**
 * The list that holds RoomRow `list` rows: a labelled `<ul>` with the list reset and the
 * rows' gap (each row draws its own rule).
 * @param props - Component props
 * @param props.label - The list's accessible name
 * @param props.children - The rows
 * @returns The list
 */
export function RoomList({ label, children }: RoomListProps): JSX.Element {
  return (
    <ul class={styles.rooms} aria-label={label}>
      {children}
    </ul>
  );
}
