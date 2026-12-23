import { describe, expect, it } from 'bun:test';
import type { CastableApp } from './app-casts';
import { appTrouble, choiceInList, chosenApp, listedApps, sameApps } from './cast-apps';

const app = (id: string, name: string, rest: Partial<CastableApp> = {}): CastableApp => ({
  id,
  rememberKey: name.toLowerCase(),
  name,
  blocked: false,
  ...rest,
});
const spotify = app('1', 'Spotify');
const firefox = [app('2', 'Firefox'), app('3', 'Firefox')];
const chosen = { key: 'spotify', name: 'Spotify' };

describe('listedApps', () => {
  it('should leave out the copy being cast, and no other', () => {
    expect(listedApps([spotify, ...firefox], [{ appId: '2' }]).map((a) => a.id)).toEqual([
      '1',
      '3',
    ]);
  });
});

describe('sameApps', () => {
  it('should see an app that came, went, was blocked or got a title, and nothing else', () => {
    expect(sameApps(firefox, structuredClone(firefox))).toBe(true);
    expect(sameApps(firefox, [firefox[0]!])).toBe(false);
    expect(sameApps([spotify], [{ ...spotify, blocked: true }])).toBe(false);
    expect(sameApps([spotify], [{ ...spotify, windowTitle: 'Radio' }])).toBe(false);
  });
});

describe('chosenApp', () => {
  it('should find a remembered app by its lasting key', () => {
    expect(chosenApp(chosen, [spotify, ...firefox])).toBe(spotify);
  });

  it('should pick neither of two copies until one is chosen', () => {
    const choice = { key: 'firefox', name: 'Firefox' };
    expect(chosenApp(choice, firefox)).toBeNull();
    expect(chosenApp({ ...choice, id: '3' }, firefox)?.id).toBe('3');
  });
});

describe('appTrouble', () => {
  it('should tell no answer yet from no list, and both from an empty one', () => {
    expect(appTrouble(chosen, null, false, [])).toBe('asking');
    expect(appTrouble(chosen, null, true, [])).toBe('failed');
    expect(appTrouble(chosen, [], false, [])).toBe('empty');
  });

  it('should keep to the last list when a later one fails', () => {
    expect(appTrouble(chosen, [spotify], true, [spotify])).toBeNull();
  });

  it('should say that the app is missing or refused', () => {
    expect(appTrouble(chosen, firefox, false, firefox)).toBe('missing');
    const blocked = [app('1', 'Spotify', { blocked: true })];
    expect(appTrouble(chosen, blocked, false, blocked)).toBe('blocked');
  });
});

describe('choiceInList', () => {
  const picked = { key: 'firefox', name: 'Firefox', id: '3' };

  it('should not give way to the other copy when the one picked closes', () => {
    expect(choiceInList(picked, [firefox[0]!])).toBeNull();
  });

  it('should wait for the app to open again when it was the only copy', () => {
    expect(choiceInList(picked, [spotify])).toEqual({ key: 'firefox', name: 'Firefox' });
  });

  it('should leave a choice that still stands alone', () => {
    expect(choiceInList(picked, firefox)).toBe(picked);
  });
});
