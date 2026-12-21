import { describe, expect, it } from 'bun:test';
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { networkHealthReasons } from '../../extension/src/test-support/locale-keys';
import {
  argOrder,
  collect,
  escape,
  pluralProblems,
  slots,
  unused,
  valuesDir,
  wordsKotlin,
  wordsXml,
  type Locale,
  type Source,
} from './android-strings';

const own: Source = { dir: 'own', keys: 'all' };

function build(locales: Record<string, Locale>, source: Source = own) {
  return collect([{ source, locales: new Map(Object.entries(locales)) }]);
}

describe('escape', () => {
  it('should escape XML and Android specials', () => {
    expect(escape(`this tab's "audio" & Account > Privacy <now>`, [], false)).toBe(
      `this tab\\'s \\"audio\\" &amp; Account &gt; Privacy &lt;now&gt;`,
    );
  });

  it('should escape backslashes before adding its own', () => {
    expect(escape(`a\\b 'c'`, [], false)).toBe(`a\\\\b \\'c\\'`);
  });

  it('should escape newlines, tabs and a leading @ or ?', () => {
    expect(escape('one\ntwo\tthree', [], false)).toBe('one\\ntwo\\tthree');
    expect(escape('@home', [], false)).toBe('\\@home');
    expect(escape('?why', [], false)).toBe('\\?why');
    expect(escape('why?', [], false)).toBe('why?');
  });

  it('should double % only when the formatter runs', () => {
    expect(escape('50% of {{name}}', ['name'], true)).toBe('50%% of %1$s');
    expect(escape('50%', [], false)).toBe('50%');
  });

  it('should keep unicode as it is', () => {
    expect(escape('“{{reason}}” …', ['reason'], true)).toBe('“%1$s” …');
  });
});

describe('positional arguments', () => {
  it('should put count first and the rest in alphabetical order', () => {
    expect(argOrder(['total', 'count', 'name', 'name'], false)).toEqual(['count', 'name', 'total']);
    expect(argOrder(['start', 'now'], false)).toEqual(['now', 'start']);
  });

  it('should always give a plural its count', () => {
    expect(argOrder([], true)).toEqual(['count']);
  });

  it('should make a number slot an Int the formatter writes', () => {
    const { words } = build({
      en: { level: 'at {{level}} now, starts at {{start}} for {{name}}' },
    });
    expect(wordsXml(words, 'en', [])).toContain('>at %1$d now, starts at %3$d for %2$s<');
    expect(wordsKotlin(words)).toContain('fun level(level: Int, name: String, start: Int): String');
  });

  it('should keep lint from asking a level to be a plural', () => {
    const { words } = build({ en: { at: 'at {{level}} now', n: '{{count}} of them' } });
    expect(wordsXml(words, 'en', [])).toContain(
      '<string name="at" tools:ignore="PluralsCandidate">at %1$d now</string>',
    );
    expect(wordsXml(words, 'en', [])).toContain('<string name="n">%1$d of them</string>');
  });

  it('should number by name, not by position in the text', () => {
    expect(escape('{{start}} after {{now}}', ['now', 'start'], true)).toBe('%2$d after %1$s');
    expect(escape('{{count}} of {{total}}', ['count', 'total'], true)).toBe('%1$d of %2$s');
  });

  it('should keep each slot on the same index in every language', () => {
    const { words } = build({
      en: { caption: 'Now {{now}}; starts at {{start}}' },
      de: { caption: 'Startet bei {{start}}, jetzt {{now}}' },
    });
    expect(wordsXml(words, 'en', [])).toContain('>Now %1$s; starts at %2$d<');
    expect(wordsXml(words, 'de', [])).toContain('>Startet bei %2$d, jetzt %1$s<');
  });
});

describe('plurals', () => {
  it('should turn _one/_other into plurals items', () => {
    const { words } = build({
      en: { rooms_count_one: '{{count}} room', rooms_count_other: '{{count}} rooms' },
    });
    const xml = wordsXml(words, 'en', []);
    expect(xml).toContain('<plurals name="rooms_count">');
    expect(xml).toContain('<item quantity="one">%1$d room</item>');
    expect(xml).toContain('<item quantity="other">%1$d rooms</item>');
    expect(wordsKotlin(words)).toContain(
      'fun roomsCount(count: Int): String = res.getQuantityString(R.plurals.rooms_count, count, count)',
    );
  });

  it('should emit whatever categories a language has', () => {
    const { words } = build({
      en: { files_one: '{{count}} file', files_other: '{{count}} files' },
      pl: {
        files_one: '{{count}} plik',
        files_few: '{{count}} pliki',
        files_many: '{{count}} plików',
        files_other: '{{count}} pliku',
      },
    });
    const xml = wordsXml(words, 'pl', []);
    expect(xml.indexOf('"one"')).toBeLessThan(xml.indexOf('"few"'));
    expect(xml).toContain('<item quantity="many">%1$d plików</item>');
  });

  it('should take the union of slots across forms', () => {
    const { words } = build({
      en: { plays_one: '{{name}} plays, with {{with}}.', plays_other: '{{names}} play.' },
    });
    expect(words[0]!.args).toEqual(['count', 'name', 'names', 'with']);
    expect(wordsKotlin(words)).toContain(
      'fun plays(count: Int, name: String, names: String, with: String)',
    );
  });

  it('should not take a key ending in _one for a plural without an _other', () => {
    const { words } = build({ en: { step_one: 'First' } });
    expect(words[0]).toMatchObject({ name: 'step_one', plural: false });
  });

  it('should reject a category the language does not use', () => {
    expect(() =>
      build({
        en: { n_one: '{{count}} n', n_other: '{{count}} ns' },
        ja: { n_one: '{{count}} 件', n_other: '{{count}} 件' },
      }),
    ).toThrow('ja has no one category');
  });

  it("should reject i18next's _zero where CLDR has no zero", () => {
    expect(() =>
      build({ en: { n_zero: 'No rooms', n_one: '{{count}} room', n_other: '{{count}} rooms' } }),
    ).toThrow('en has no zero category');
  });

  it('should take every category Arabic uses', () => {
    const forms = Object.fromEntries(
      ['zero', 'one', 'two', 'few', 'many', 'other'].map((c) => [`n_${c}`, `{{count}} ${c}`]),
    );
    const { words, warnings } = build({
      en: { n_one: '{{count}} n', n_other: '{{count}} ns' },
      ar: forms,
    });
    expect(warnings).toEqual([]);
    expect(wordsXml(words, 'ar', [])).toContain('<item quantity="zero">%1$d zero</item>');
  });

  it('should warn of a category the language needs and lacks', () => {
    const { warnings } = build({
      en: { n_one: '{{count}} n', n_other: '{{count}} ns' },
      pl: { n_one: '{{count}} plik', n_other: '{{count}} pliku' },
    });
    expect(warnings).toEqual(['own/pl.json: n: pl has no _few, _many']);
  });

  it('should require {{count}} in a one that covers more than 1', () => {
    const forms = new Map([
      ['one', 'Одна комната'],
      ['few', '{{count}} комнаты'],
      ['many', '{{count}} комнат'],
      ['other', '{{count}} комнаты'],
    ]);
    expect(pluralProblems(forms, 'ru', 'k').errors).toEqual([
      'k_one: ru uses one for 21 too, so it needs {{count}}',
    ]);
    expect(
      pluralProblems(
        new Map([
          ['one', 'One room'],
          ['other', 'x'],
        ]),
        'en',
        'k',
      ).errors,
    ).toEqual([]);
  });

  it('should reject a translated plural without _other', () => {
    expect(() =>
      build({
        en: { n_one: '{{count}} n', n_other: '{{count}} ns' },
        de: { n_one: '{{count}} n' },
      }),
    ).toThrow('no _other');
  });
});

describe('names and selection', () => {
  it('should map dots to underscores and camel-case the accessor', () => {
    const { words } = build({ en: { 'network.room_grouped': 'x' } });
    expect(words.map((w) => w.name)).toEqual(['network_room_grouped']);
    expect(wordsKotlin(words)).toContain('val networkRoomGrouped: String');
  });

  it('should reject a key that is not a resource or Kotlin name', () => {
    expect(() => build({ en: { 'Room-Name': 'x' } })).toThrow('resource name');
    expect(() => build({ en: { class: 'x' } })).toThrow('Kotlin keyword');
  });

  it('should backtick a Kotlin keyword slot', () => {
    const { words } = build({ en: { greet: 'Hi {{in}}' } });
    expect(wordsKotlin(words)).toContain(
      'fun greet(`in`: String): String = res.getString(R.string.greet, `in`)',
    );
  });

  it('should take only the listed keys from a shared source', () => {
    const shared: Source = { dir: 'ext', keys: ['a', 'n'] };
    const { words } = build({ en: { a: 'A', b: 'B', n_one: '1', n_other: '{{count}}' } }, shared);
    expect(words.map((w) => w.name)).toEqual(['a', 'n']);
  });

  it('should fail when a listed key is missing', () => {
    expect(() => build({ en: { a: 'A' } }, { dir: 'ext', keys: ['a', 'gone'] })).toThrow(
      'has no gone',
    );
  });

  it('should fail when two sources make the same name', () => {
    expect(() =>
      collect([
        { source: { dir: 'ext', keys: ['a'] }, locales: new Map([['en', { a: 'A' }]]) },
        { source: own, locales: new Map([['en', { a: 'mine' }]]) },
      ]),
    ).toThrow('both a');
  });

  it('should map a language tag to its resource directory', () => {
    expect(valuesDir('en')).toBe('values');
    expect(valuesDir('de')).toBe('values-de');
    expect(valuesDir('pt-BR')).toBe('values-b+pt+BR');
    expect(valuesDir('zh-Hans')).toBe('values-b+zh+Hans');
  });

  it('should leave a word out of a language that lacks it', () => {
    const { words, langs } = build({ en: { a: 'A', b: 'B' }, de: { a: 'Ä' } });
    expect(langs).toEqual(['en', 'de']);
    const de = wordsXml(words, 'de', []);
    expect(de).toContain('name="a"');
    expect(de).not.toContain('name="b"');
    expect(wordsXml(words, 'en', [])).toContain('tools:ignore="MissingTranslation"');
  });
});

describe('rejected syntax', () => {
  it.each([
    ['{{n, number}}', 'plain'],
    ['{{- html}}', 'plain'],
    ["$t('other')", 'nesting'],
    ['Open <0>Settings</0>', 'Trans'],
    [' padded', 'whitespace'],
    ['two  spaces', 'whitespace'],
  ])('should reject %p', (text, message) => {
    expect(() => slots(text, 'k')).toThrow(message);
  });

  it('should allow the no-break spaces French typography uses', () => {
    expect(slots('Pièce\u00a0: {{name}}\u202f!', 'k')).toEqual(['name']);
    expect(slots('« {{name}}\u00a0»', 'k')).toEqual(['name']);
  });

  it('should reject a translation slot English does not have', () => {
    expect(() => build({ en: { a: 'Hi {{name}}' }, de: { a: 'Hallo {{nom}}' } })).toThrow(
      '{{nom}}',
    );
  });

  it('should reject a translated key English does not have', () => {
    expect(() => build({ en: { a: 'A' }, de: { z: 'Z' } })).toThrow('not in en.json');
  });

  it('should mark a % without arguments unformatted', () => {
    const { words } = build({ en: { pct: '100% sure' } });
    expect(wordsXml(words, 'en', [])).toContain(
      '<string name="pct" formatted="false">100% sure</string>',
    );
  });
});

describe('unused', () => {
  const { words } = build({ en: { volume_fixed: 'F', volume_fixed_hint: 'H', tile_label: 'T' } });

  it('should find accessors named nowhere, by whole word', () => {
    expect(unused(words, 'words.volumeFixedHint', '')).toEqual(['volume_fixed', 'tile_label']);
  });

  it('should not count a comment or a local of the same name as a use', () => {
    expect(
      unused(
        words,
        '// shown with words.volumeFixed\n/* words.tileLabel */ val volumeFixedHint = 1',
        '',
      ),
    ).toEqual(['volume_fixed', 'volume_fixed_hint', 'tile_label']);
  });

  it('should count a manifest reference as a use', () => {
    expect(
      unused(
        words,
        'words.volumeFixed + words.volumeFixedHint',
        'android:label="@string/tile_label"',
      ),
    ).toEqual([]);
  });
});

describe('network health', () => {
  it('should have a problem in Connection.kt for every reason core gives', () => {
    const repo = join(import.meta.dir, '../../..');
    const connection = readFileSync(
      join(repo, 'apps/android/app/src/main/kotlin/com/thaumiccast/android/core/Connection.kt'),
      'utf8',
    );
    const reasons = networkHealthReasons(repo);
    expect(reasons.length).toBeGreaterThan(0);
    expect(reasons.filter((reason) => !connection.includes(`"${reason}"`))).toEqual([]);
  });
});
