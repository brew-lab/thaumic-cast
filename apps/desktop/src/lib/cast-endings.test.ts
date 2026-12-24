import { describe, expect, it } from 'bun:test';
import { SpeakerRemovalReasonSchema } from '@thaumic-cast/protocol';
import en from '../locales/en.json';
import type { AppCastEnded } from './app-casts';
import {
  endingOf,
  endingWords,
  failedRooms,
  isTold,
  refusedStart,
  withEnding,
} from './cast-endings';

const names = { app: 'Spotify', max: 5, room: (ip: string) => `room ${ip}` };
const failed = (speakerIp: string, error: string) => ({ speakerIp, success: false, error });
const ended = (rest: Partial<AppCastEnded>): AppCastEnded => ({
  castId: '1',
  name: 'Spotify',
  reason: 'app_closed',
  rooms: ['a'],
  ...rest,
});

describe('refusedStart', () => {
  it('should say nothing when the user stopped it', () => {
    expect(refusedStart('stopped', names)).toBeNull();
  });

  it('should name the limit, and the app that closed', () => {
    expect(refusedStart('too_many_casts', names)?.lead.params).toEqual({ max: 5 });
    expect(refusedStart('app_gone', names)?.text).toEqual({
      key: 'auto_stop_process_exited',
      params: { app: 'Spotify' },
    });
  });

  it('should leave the reason for a refused app to the line under it', () => {
    expect(refusedStart('app_blocked', names)?.text).toBeUndefined();
  });

  it('should say where a Mac allows it to hear other apps', () => {
    expect(refusedStart('not_permitted', names)?.text?.key).toBe('cast.not_permitted');
  });

  it('should have words for a code it does not know', () => {
    expect(refusedStart('anything', names)?.text?.key).toBe('cast.try_again_text');
  });
});

describe('failedRooms', () => {
  it('should blame UPnP, then a room that never fetched, then one that is silent', () => {
    const all = [
      failed('a', 'no idea'),
      failed('b', 'not_answering'),
      failed('c', 'never_fetched'),
      failed('d', 'speakers_upnp_disabled'),
    ];
    expect(failedRooms(all, names)).toHaveProperty('lead.key', 'notice_lead_upnp_disabled');
    expect(failedRooms(all.slice(0, 3), names)).toEqual({ neverFetched: 'c' });
    expect(failedRooms(all.slice(0, 2), names)).toHaveProperty('lead.params', { name: 'room b' });
    expect(failedRooms(all.slice(0, 1), names)).toHaveProperty(
      'lead.key',
      'castbar_lead_playback_failed',
    );
  });
});

describe('endingOf', () => {
  it('should say nothing of a cast the user stopped, or whose room has a Notice', () => {
    expect(endingOf(ended({ reason: 'stopped' }))).toBeNull();
    const lost = { reason: 'rooms_lost', lastRoom: { speakerIp: 'a', reason: 'never_fetched' } };
    expect(endingOf(ended(lost as Partial<AppCastEnded>))).toBeNull();
  });

  it('should have words when the core gives no reason', () => {
    expect(endingOf(ended({ reason: 'rooms_lost', lastRoom: { speakerIp: 'a' } }))?.key).toBe(
      'auto_stop_playback_stopped',
    );
  });
});

describe('the reasons a room leaves', () => {
  it('should all have words, for the end of a cast and for a note', () => {
    for (const reason of SpeakerRemovalReasonSchema.options.filter(isTold)) {
      expect(en).toHaveProperty([`auto_stop_${reason}`]);
      expect(en).toHaveProperty([`speaker_removed_${reason}`]);
    }
  });
});

describe('withEnding', () => {
  const slept = (room: string) => endingOf(ended({ reason: 'slept', rooms: [room] }))!;

  it('should tell casts that ended for one reason together', () => {
    const both = withEnding(slept('a'), slept('b'));
    expect(endingWords(both, names.room)).toEqual([
      { key: 'cast_ended', params: { name: 'room a + room b' } },
      { key: 'cast.ended_sleep', params: { app: '', name: [] } },
    ]);
  });

  it('should let another reason, or another app, take its place', () => {
    const spotify = endingOf(ended({}))!;
    const vlc = endingOf(ended({ name: 'VLC' }))!;
    expect(withEnding(slept('a'), spotify)).toBe(spotify);
    expect(withEnding(spotify, vlc)).toBe(vlc);
  });
});
