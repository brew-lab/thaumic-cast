/**
 * The commands and types of casting an app from this window. Rust defines them
 * (`thaumic-core`'s `app_cast` and the app's `api/app_casts.rs`); they are for this window only
 * and are never reached over HTTP or WebSocket.
 */
import { invoke } from '@tauri-apps/api/core';
import type { PlaybackResult, SpeakerRemovalReason, StartVolume } from '@thaumic-cast/protocol';

/** An app that is open now and can be cast. */
export interface CastableApp {
  /** This running copy. It means nothing once the copy has closed, so it is never stored. */
  id: string;
  /** The same the next time the app runs. */
  rememberKey: string;
  /** Its name, never with a window's title. */
  name: string;
  /** Its window's title, only when two entries share a name. */
  windowTitle?: string;
  /** The system refuses to have it captured. */
  blocked: boolean;
}

/** One cast of an app. */
export interface AppCast {
  /** Names it in every command. */
  castId: string;
  /** How far it has come. `stopping` can follow either of the others. */
  phase: 'starting' | 'casting' | 'stopping';
  /** A room of it has played. It stays true while the cast stops. */
  played: boolean;
  /** The running copy ({@link CastableApp.id}). */
  appId: string;
  /** See {@link CastableApp.rememberKey}. */
  rememberKey: string;
  /** The app's name. */
  name: string;
  /** Its picture, as a data URL. */
  icon: string | null;
  /** Speaker IPs: the rooms that play, then those {@link joining}. */
  rooms: string[];
  /** Speaker IPs: the rooms on their way in, asked for and not tried yet. */
  joining: string[];
  /** Its stream, or null until the app is open. */
  streamId: string | null;
  /** The app made a sound in the last second or so. */
  sounding: boolean;
  /** The app has made a sound since the cast began. */
  heard: boolean;
  /** The cast has low delay. Settled once there is a {@link streamId}. */
  lowDelay: boolean;
}

/** A cast that played and is over. */
export interface AppCastEnded {
  /** The cast. */
  castId: string;
  /** The app's name. */
  name: string;
  /** Why it ended. */
  reason: 'stopped' | 'app_closed' | 'capture_failed' | 'rooms_lost' | 'slept';
  /** The IPs of the rooms it played in, as last seen. */
  rooms: string[];
  /** The room whose loss ended it, with `rooms_lost`. */
  lastRoom?: { speakerIp: string; reason?: SpeakerRemovalReason };
}

/** Everything there is to know of this window's casts. The payload of `app-casts-changed`. */
export interface AppCastsState {
  /** The casts, in the order they were started. */
  casts: AppCast[];
  /** The last casts that ended, oldest first. */
  ended: AppCastEnded[];
  /** The computer's mute: the user's wish, and whether the system refused it. */
  mute: { on: boolean; failed: boolean };
}

/** A room to cast to, as `get_groups` names its members. */
export interface CastRoom {
  /** The room's player UUID. */
  uuid: string;
  /** The room's address. */
  ip: string;
}

/** A room's level. */
export interface RoomVolume {
  /** 0 to 100. */
  volume: number;
  /** Muted. */
  muted: boolean;
  /** Its output is fixed, so its level cannot be set; absent when it did not say. */
  fixed?: boolean;
}

/** The payload of `room-volume-changed`. */
export interface RoomVolumePayload {
  /** The speaker. */
  speakerIp: string;
  /** Its level. */
  volume: number;
  /** Its output is fixed; absent when that is not known. */
  fixed?: boolean;
  /** The room's own level inside a cast, not its Sonos group's. */
  own: boolean;
}

/** The payload of `room-mute-changed`. */
export interface RoomMutePayload {
  /** The speaker. */
  speakerIp: string;
  /** Muted. */
  muted: boolean;
  /** The room's own mute inside a cast, not its Sonos group's. */
  own: boolean;
}

/**
 * Asks whether this computer's apps can be cast.
 * @returns True where they can; an app that predates the question cannot
 */
export const getCanCastApps = async (): Promise<boolean> =>
  (await invoke<{ canCastApps?: boolean }>('get_capture_capabilities')).canCastApps === true;

/**
 * Lists the apps that can be cast.
 * @returns The apps, by name; none at all is an answer
 */
export const listCastableApps = (): Promise<CastableApp[]> => invoke('list_castable_apps');

/**
 * Reads this window's casts. Listen for `app-casts-changed` first, so nothing is missed.
 * @returns The state now
 */
export const getAppCasts = (): Promise<AppCastsState> => invoke('get_app_casts');

/**
 * Casts an app. The cast is in the state at once; the answer comes when every room was tried.
 * @param appId - The app, from the last list
 * @param rooms - The rooms
 * @param startVolume - The levels they start at
 * @param lowDelay - Ask for low delay, which the core gives only while it corrects clock drift
 * @returns The cast, and what each room did
 */
export const startAppCast = (
  appId: string,
  rooms: CastRoom[],
  startVolume: StartVolume | undefined,
  lowDelay: boolean,
): Promise<{ castId: string; rooms: PlaybackResult[] }> =>
  invoke('start_app_cast', { appId, rooms, startVolume, lowDelay });

/**
 * Stops a cast, one that is starting too.
 * @param castId - The cast
 * @returns Resolves once it has gone
 */
export const stopAppCast = (castId: string): Promise<void> => invoke('stop_app_cast', { castId });

/**
 * Adds rooms to a cast.
 * @param castId - The cast
 * @param rooms - Rooms that are not in it
 * @param startVolume - The levels they start at
 * @returns What each room did
 */
export const addAppCastRooms = (
  castId: string,
  rooms: CastRoom[],
  startVolume?: StartVolume,
): Promise<PlaybackResult[]> => invoke('add_app_cast_rooms', { castId, rooms, startVolume });

/**
 * Takes a room out of a cast.
 * @param castId - The cast
 * @param speakerIp - The room
 * @returns Resolves once it has left; rejects with `still_playing` when it would not stop
 */
export const removeAppCastRoom = (castId: string, speakerIp: string): Promise<void> =>
  invoke('remove_app_cast_room', { castId, speakerIp });

/**
 * Says whether to mute this computer while casts play.
 * @param muted - Mute it
 * @returns Resolves once it is carried out, or refused (which the state says)
 */
export const setAppCastMute = (muted: boolean): Promise<void> =>
  invoke('set_app_cast_mute', { muted });

/**
 * Reads a room's level.
 * @param speakerIp - The room
 * @returns Its level: its own inside a cast, else its Sonos group's
 */
export const getRoomVolume = (speakerIp: string): Promise<RoomVolume> =>
  invoke('get_room_volume', { speakerIp });

/**
 * Sets a room's level.
 * @param speakerIp - The room
 * @param volume - 0 to 100
 * @param group - The whole cast it plays in, which keeps the rooms' balance
 * @returns Resolves once the speaker took it
 */
export const setRoomVolume = (speakerIp: string, volume: number, group: boolean): Promise<void> =>
  invoke('set_room_volume', { speakerIp, volume, group });

/**
 * Mutes or unmutes a room.
 * @param speakerIp - The room
 * @param muted - Mute it
 * @param group - The whole cast it plays in
 * @returns Resolves once the speaker took it
 */
export const setRoomMute = (speakerIp: string, muted: boolean, group: boolean): Promise<void> =>
  invoke('set_room_mute', { speakerIp, muted, group });
