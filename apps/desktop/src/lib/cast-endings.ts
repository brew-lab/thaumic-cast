/** What the Cast page says of a start that failed and of casts that ended. */
import {
  SPEAKER_NEVER_FETCHED,
  SPEAKER_NOT_ANSWERING,
  SPEAKERS_UPNP_DISABLED,
  type PlaybackResult,
  type SpeakerRemovalReason,
} from '@thaumic-cast/protocol';
import type { AppCastEnded } from './app-casts';
import type { Words } from './words';

/** A start's failure, as the CastBar says it. */
export interface StartFailure {
  /** What happened. */
  lead: Words;
  /** Why, and what to do. */
  text?: Words;
}

/** What a failure's words name. */
export interface FailureNames {
  /** The app. */
  app: string;
  /** The server's limit. */
  max: number;
  /** Names a room by its IP. */
  room: (ip: string) => string;
}

const DID_NOT_START: Words = { key: 'castbar_lead_cast_failed' };

/**
 * The words for a start that was refused, or broke off before a room was tried.
 * @param code - The command's error code
 * @param names - What the words name
 * @returns The words, or null when there is nothing to say (the user stopped it)
 */
export function refusedStart(code: string, names: FailureNames): StartFailure | null {
  const { app, max } = names;
  switch (code) {
    case 'stopped':
      return null;
    case 'app_gone':
      return { lead: DID_NOT_START, text: { key: 'auto_stop_process_exited', params: { app } } };
    case 'app_blocked':
      // The line under the app says why.
      return { lead: DID_NOT_START };
    case 'not_permitted':
      return { lead: DID_NOT_START, text: { key: 'cast.not_permitted' } };
    case 'too_many_casts':
      return {
        lead: { key: 'castbar_lead_max_sessions', params: { max } },
        text: { key: 'error_max_sessions', params: { max } },
      };
    default:
      return { lead: DID_NOT_START, text: { key: 'cast.try_again_text' } };
  }
}

/**
 * Why no room of a start played, the cause to blame first as the extension picks it.
 * @param results - What each room did; none succeeded
 * @param names - What the words name
 * @returns The words, or the IP of a room that never fetched the audio, whose notice says it
 */
export function failedRooms(
  results: readonly PlaybackResult[],
  names: FailureNames,
): StartFailure | { neverFetched: string } {
  const blamed = (error: string): PlaybackResult | undefined =>
    results.find((result) => result.error === error);
  if (blamed(SPEAKERS_UPNP_DISABLED)) {
    return { lead: { key: 'notice_lead_upnp_disabled' }, text: { key: 'error_upnp_disabled' } };
  }
  const unfetched = blamed(SPEAKER_NEVER_FETCHED);
  if (unfetched) return { neverFetched: unfetched.speakerIp };
  const silent = blamed(SPEAKER_NOT_ANSWERING);
  if (silent) {
    return {
      lead: { key: 'speaker_lead_not_answering', params: { name: names.room(silent.speakerIp) } },
      text: { key: 'error_not_answering' },
    };
  }
  return { lead: { key: 'castbar_lead_playback_failed' }, text: { key: 'error_playback_failed' } };
}

/**
 * Whether a room that left a cast by itself is told in the cast's words. One that never fetched
 * the audio has a notice, and one the user took out needs none.
 * @param reason - Why it left, if the core has a reason
 * @returns True to tell it
 */
export function isTold(reason: string | undefined): reason is SpeakerRemovalReason {
  return reason !== undefined && reason !== SPEAKER_NEVER_FETCHED && reason !== 'user_removed';
}

/** One ending, or several told as one, before it is translated. */
export interface Ending {
  /** Why: the string after "Cast to Kitchen ended." */
  key: string;
  /** The app the reason names, if it names one. */
  app?: string;
  /** The IPs of the rooms the casts played in. */
  rooms: string[];
  /** The IPs of the rooms the reason names. */
  blamed: string[];
}

/**
 * How a cast's end is told.
 * @param ended - The cast
 * @returns The ending, or null when it is told elsewhere (the user stopped it, or a notice says it)
 */
export function endingOf(ended: AppCastEnded): Ending | null {
  const { reason, name, rooms, lastRoom } = ended;
  switch (reason) {
    case 'stopped':
      return null;
    case 'app_closed':
      return { key: 'auto_stop_process_exited', app: name, rooms, blamed: [] };
    case 'capture_failed':
      return { key: 'auto_stop_capture_error', rooms, blamed: [] };
    case 'slept':
      return { key: 'cast.ended_sleep', rooms, blamed: [] };
    case 'rooms_lost': {
      // The core has no reason: "for a reason this app has no word for".
      const why = lastRoom?.reason ?? 'playback_stopped';
      if (!isTold(why)) return null;
      return { key: `auto_stop_${why}`, rooms, blamed: lastRoom ? [lastRoom.speakerIp] : rooms };
    }
  }
}

/**
 * Tells an ending together with one still shown, if both have the same reason: casts that end
 * together come one after the other. Otherwise the newer one takes its place.
 * @param shown - The ending still shown, or null
 * @param next - The new one
 * @returns What to show
 */
export function withEnding(shown: Ending | null, next: Ending): Ending {
  if (!shown || shown.key !== next.key || shown.app !== next.app) return next;
  return {
    ...next,
    rooms: [...new Set([...shown.rooms, ...next.rooms])],
    blamed: [...new Set([...shown.blamed, ...next.blamed])],
  };
}

/**
 * The words of an ending: "Cast to Kitchen + Office ended", then why.
 * @param ending - The ending
 * @param roomName - Names a room by its IP
 * @returns The two sentences, without the first one's full stop
 */
export function endingWords(ending: Ending, roomName: (ip: string) => string): [Words, Words] {
  return [
    { key: 'cast_ended', params: { name: ending.rooms.map(roomName).join(' + ') } },
    {
      key: ending.key,
      params: { app: ending.app ?? '', name: ending.blamed.map(roomName) },
    },
  ];
}
