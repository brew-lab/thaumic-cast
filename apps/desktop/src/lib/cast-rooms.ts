/**
 * The Cast page's rules over rooms: which are held, which are chosen for the user, and what a
 * cast to the chosen ones does. The rules shared with the extension are in
 * `@thaumic-cast/protocol` (`room-sets`, `cast-plan`).
 */
import {
  castBarLines,
  choiceOnOpen,
  EMPTY_ROOM_SETS,
  EVERYWHERE_FROM,
  holderOfRoom,
  planCast,
  roomAvailability,
  roomByIp,
  type Room,
  type RoomId,
  type RoomRef,
  type SonosStateSnapshot,
  type SpeakerAvailability,
} from '@thaumic-cast/protocol';
import type { NowPlaying } from '../state/store';
import type { Words } from './words';

/** A cast, by the rooms it holds. */
export interface CastHere {
  /** The IPs of its rooms, those on their way in too. */
  ips: readonly string[];
  /** The app's name, or the title of what a browser plays; none when it is not known. */
  name?: string;
  /** Who it is by and where it comes from: "Neil Young · YouTube". */
  detail?: string;
  /** The app's icon. */
  art?: string;
  /** It is a whole browser, which goes by that and not by one of its tabs. */
  wholeBrowser?: boolean;
}

/**
 * What a cast is called.
 * @param cast - The cast, if there is one
 * @param t - Translates a key
 * @returns Its name, or undefined when it is not known
 */
export function castName(
  cast: CastHere | undefined,
  t: (key: string) => string,
): string | undefined {
  return cast?.wholeBrowser ? t('whole_browser') : cast?.name;
}

/**
 * A browser's cast in words. A page that gives no title is named by its site.
 * @param media - What it plays, if the client has said
 * @returns Its name and detail, each only when there is one
 */
export function describeMedia(media?: NowPlaying): Omit<CastHere, 'ips'> {
  if (media?.wholeBrowser) return { wholeBrowser: true };
  if (!media?.title) return { name: media?.source || undefined };
  const detail = [media.artist, media.source].filter(Boolean).join(' · ');
  return { name: media.title, detail: detail || undefined };
}

/** What the rules read. */
export interface RoomsNow {
  /** The rooms here now, by name. */
  rooms: readonly Room[];
  /** The Sonos state. */
  sonos: SonosStateSnapshot;
  /** The IPs of the speakers that play a cast. */
  casting: readonly string[];
  /**
   * The IPs of the rooms in a cast or on their way into one. Until a room plays it is still in
   * its old Sonos group, so it counts by its own IP and not by its coordinator's.
   */
  held: ReadonlySet<string>;
  /** The casts there are, this window's and the browsers'. */
  casts: readonly CastHere[];
}

/**
 * The cast that holds a room.
 * @param room - The room
 * @param casts - The casts there are
 * @returns The cast, or undefined for a room in none
 */
export function castHolding(room: Room, casts: readonly CastHere[]): CastHere | undefined {
  return holderOfRoom(room, casts, (cast) => cast.ips);
}

/**
 * What a room is doing.
 * @param room - The room
 * @param now - The rooms now
 * @returns Its availability
 */
export function availabilityOf(room: Room, now: RoomsNow): SpeakerAvailability {
  return now.held.has(room.ip) ? 'casting' : roomAvailability(room, now.sonos, [...now.casting]);
}

/**
 * The rooms chosen for the user as the picker opens: the last cast's that no cast holds, else a
 * free one. Nothing else ever chooses a room for them.
 * @param lastCast - The rooms of the last cast
 * @param now - The rooms now
 * @returns The rooms
 */
export function openChoice(lastCast: RoomRef[], now: RoomsNow): RoomId[] {
  return choiceOnOpen(
    { ...EMPTY_ROOM_SETS, lastCast },
    now.rooms.filter((room) => !now.held.has(room.ip)),
    now.sonos,
    [...now.casting],
  );
}

/**
 * The rooms a picker that comes back has: those its cast had, without any another cast holds.
 * @param ips - The rooms the cast had
 * @param now - The rooms now
 * @returns The rooms
 */
export function returnedChoice(ips: readonly string[], now: RoomsNow): RoomId[] {
  return ips.flatMap((ip) => {
    const room = roomByIp(now.rooms, ip);
    return room && availabilityOf(room, now) !== 'casting' ? [room.id] : [];
  });
}

/**
 * Unticks the rooms another cast has taken since the window was last looked at. One the user
 * had ticked although a cast held it stays.
 * @param choice - The rooms chosen
 * @param heldBefore - The IPs held when the window was left
 * @param now - The rooms now
 * @returns The rooms still chosen
 */
export function withoutTaken(
  choice: readonly RoomId[],
  heldBefore: ReadonlySet<string>,
  now: RoomsNow,
): RoomId[] {
  return choice.filter((id) => {
    const ip = now.rooms.find((room) => room.id === id)?.ip;
    return ip === undefined || heldBefore.has(ip) || !now.held.has(ip);
  });
}

/**
 * Chooses or unchooses a room, keeping the order chosen.
 * @param ids - The rooms chosen
 * @param id - The room
 * @param on - Choose it
 * @returns The rooms chosen now
 */
export function toggled(ids: readonly RoomId[], id: RoomId, on: boolean): RoomId[] {
  return [...ids.filter((x) => x !== id), ...(on ? [id] : [])];
}

/** The line above Cast, before its words are translated. */
export interface RoomsLine {
  /** The rooms to begin with, or 'everywhere'; empty when what follows names the only one. */
  rooms: string[] | 'everywhere';
  /** What the cast does to them, naming the rooms it does it to. */
  effects: Words[];
}

/**
 * The line above Cast: the rooms, always, because their list may be out of view, then what a cast
 * to them does.
 * @param ids - The rooms chosen
 * @param now - The rooms now
 * @param list - Joins names into a list
 * @returns The line
 */
export function roomsLine(
  ids: readonly RoomId[],
  now: RoomsNow,
  list: (names: readonly string[]) => string,
): RoomsLine {
  const names = now.rooms.filter((room) => ids.includes(room.id)).map((room) => room.name);
  const plan = planCast(ids, now.rooms, { regroup: true, transport: now.sonos.transportStates });
  const effects = castBarLines(
    plan,
    now.rooms,
    (room) => availabilityOf(room, now),
    (room) => castHolding(room, now.casts),
    list,
  );
  if (names.length === 1 && effects.length > 0) return { rooms: [], effects };
  const every = names.length === now.rooms.length && names.length >= EVERYWHERE_FROM;
  return { rooms: every ? 'everywhere' : names, effects };
}
