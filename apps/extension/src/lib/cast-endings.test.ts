import { describe, expect, it } from 'bun:test';
import { withEnding, type Ending } from './cast-endings';

const lost = (...rooms: string[]): Ending => ({
  key: 'auto_stop_connection_lost',
  rooms,
  blamed: rooms.slice(0, 1),
});

describe('withEnding', () => {
  it('should tell casts that end for the same reason together', () => {
    expect(withEnding(lost('Kitchen'), lost('Office', 'Study'))).toEqual({
      key: 'auto_stop_connection_lost',
      rooms: ['Kitchen', 'Office', 'Study'],
      blamed: ['Kitchen', 'Office'],
    });
  });

  it('should give way to a newer ending for another reason', () => {
    const next: Ending = { key: 'auto_stop_source_changed', rooms: ['Office'], blamed: ['Office'] };
    expect(withEnding(lost('Kitchen'), next)).toEqual(next);
  });

  it('should tell an ending on its own when none is shown', () => {
    expect(withEnding(undefined, lost('Kitchen'))).toEqual(lost('Kitchen'));
  });

  it('should only join endings whose reasons print the same values', () => {
    const pcm = (room: string, rate: number): Ending => ({
      key: 'auto_stop_pcm_rate_changed',
      params: { declared: 48000, rate },
      rooms: [room],
      blamed: [room],
    });
    expect(withEnding(pcm('Kitchen', 44100), pcm('Office', 96000))).toEqual(pcm('Office', 96000));
    expect(withEnding(pcm('Kitchen', 44100), pcm('Office', 44100)).rooms).toEqual([
      'Kitchen',
      'Office',
    ]);
    const bare = { ...pcm('Office', 44100), params: undefined };
    expect(withEnding(pcm('Kitchen', 44100), bare)).toEqual(bare);
  });

  it('should name a room once', () => {
    const both = withEnding(lost('Kitchen', 'Study'), lost('Kitchen'));
    expect(both.rooms).toEqual(['Kitchen', 'Study']);
    expect(both.blamed).toEqual(['Kitchen']);
  });
});
