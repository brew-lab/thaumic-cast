/**
 * What a picker's row says of its room's level (DESIGN.md P-start): how loud the room is now,
 * and where the cast starts it. The rule for the start itself is the protocol's
 * (`plannedStartLevel`), which the companion follows; nothing here reads a speaker or sends
 * anything.
 */
import { plannedStartLevel } from '@thaumic-cast/protocol';

/** What is known about a room's level before Cast. */
export interface StartLevelLevel {
  /** The room's level read before casting; undefined while it is not known. */
  now?: number;
  /** A level set by hand for this cast only; the app keeps it, no speaker is told. */
  set?: number;
  /** A fixed output (line level): the level is never set. */
  fixed?: boolean;
}

/** The words the level needs, from the app's locale (the UI package holds none). */
export interface StartLevelStrings {
  /** `start_level_speaker`: "{{name}} start level", the arrow's and the slider's name. */
  label: (name: string) => string;
  /** `room_level_now`: "at {{level}} now", spoken after the room's name. */
  levelNow: (now: number) => string;
  /** `start_level_starts_at`: "starts at {{start}}", spoken when that is another level. */
  startsAt: (start: number) => string;
  /** `start_level_capped_from`: "capped from {{now}}", spoken with the slider's level. */
  cappedFrom: (now: number) => string;
  /** `start_level_now_short`: "now {{now}}", spoken with a slider's level set by hand. */
  nowShort: (now: number) => string;
  /**
   * `start_level_unknown`: "not known yet; starts no louder than {{limit}}", spoken; with
   * null (`volume_not_known`) it says only that the level is not known yet.
   */
  unknown: (limit: number | null) => string;
  /** `volume_fixed`: "Fixed". */
  fixed: string;
  /** `volume_fixed_hint`: "fixed level; turn the amplifier instead", spoken. */
  fixedSpoken: string;
}

/** The level on a picker's row, shown and spoken. */
export interface LevelWords {
  /** The level now: the number, "…" while it is not known, "Fixed" for a fixed output. */
  now: string;
  /** Where the cast starts the room, for a chosen room that starts at another level. */
  start?: string;
  /** Both in words: "at 41 now, starts at 30". */
  spoken: string;
}

/**
 * The level a row shows and says: the room's level now, and, once the room is chosen, where
 * the cast starts it if that is another level.
 * @param level - What is known about the room's level
 * @param limit - "Start no louder than", or null when it is off
 * @param chosen - The room is chosen
 * @param strings - The words, from the app's locale
 * @returns What to show and say
 */
export function levelWords(
  level: StartLevelLevel,
  limit: number | null,
  chosen: boolean,
  strings: StartLevelStrings,
): LevelWords {
  const { now, set, fixed } = level;
  if (fixed) return { now: strings.fixed, spoken: strings.fixedSpoken };
  const start = chosen ? plannedStartLevel(now, limit ?? undefined, set) : undefined;
  const shown = now === undefined ? '…' : String(now);
  const heard =
    now !== undefined
      ? strings.levelNow(now)
      : strings.unknown(chosen && start === undefined ? limit : null);
  if (start === undefined || start === now) return { now: shown, spoken: heard };
  return { now: shown, start: String(start), spoken: `${heard}, ${strings.startsAt(start)}` };
}

/**
 * The start slider's `aria-valuetext`: the level, and why it is not the room's level now.
 * @param level - What is known about the room's level
 * @param limit - "Start no louder than", or null when it is off
 * @param strings - The words, from the app's locale
 * @returns The words: "30, capped from 72", "24, now 41", "18"
 */
export function startValueText(
  level: StartLevelLevel,
  limit: number | null,
  strings: StartLevelStrings,
): string {
  const { now, set } = level;
  const start = plannedStartLevel(now, limit ?? undefined, set);
  if (start === undefined) return strings.unknown(limit);
  if (now === undefined || now === start) return String(start);
  return `${start}, ${set === undefined ? strings.cappedFrom(now) : strings.nowShort(now)}`;
}
