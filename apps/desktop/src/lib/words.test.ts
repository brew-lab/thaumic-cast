import { describe, expect, it } from 'bun:test';
import { joinSentences, listFormat, sayWords } from './words';

describe('sayWords', () => {
  it('should join a list of names, and leave the rest', () => {
    const t = (key: string, params?: Record<string, unknown>): string =>
      `${key} ${JSON.stringify(params)}`;
    expect(
      sayWords(
        { key: 'k', params: { count: 2, names: ['Kitchen', 'Patio'] } },
        t,
        listFormat('en'),
      ),
    ).toBe('k {"count":2,"names":"Kitchen and Patio"}');
  });
});

describe('joinSentences', () => {
  it('should add only the full stops that are missing between them', () => {
    expect(joinSentences(['Cast to Kitchen ended', 'Spotify closed.'])).toBe(
      'Cast to Kitchen ended. Spotify closed.',
    );
    expect(joinSentences(['Stopped 3 casts.', 'All of them.'])).toBe(
      'Stopped 3 casts. All of them.',
    );
    expect(joinSentences(['Kitchen left this cast'])).toBe('Kitchen left this cast');
  });
});
