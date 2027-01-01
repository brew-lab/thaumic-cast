/**
 * Writes the phone app's words from the shared locale JSON, so no string is copied by hand.
 *
 *   bun apps/android/scripts/android-strings.ts           # write
 *   bun apps/android/scripts/android-strings.ts --check   # fail when the output is stale
 *
 * It reads three sources in i18next's JSON format (`{{var}}` slots, `_one`/`_other` plural
 * suffixes): the extension's and the desktop app's `src/locales/<lang>.json`, of which only the
 * keys in {@link SHARED_KEYS} and {@link DESKTOP_KEYS} are taken, so a shared word stays
 * single-sourced there, and `apps/android/locales/<lang>.json`, the phone's own words, all taken.
 * It writes `res/values/words.xml` for English, `res/values-<qualifier>/words.xml` for each other
 * language, and `Words.kt`, a Kotlin accessor per word with a named parameter per slot.
 *
 * Slots become positional arguments: `count` first, then the rest in alphabetical order, so an
 * index never depends on the wording or on a translation's word order, and call sites pass them by
 * name. The slots in {@link NUMERIC_SLOTS} are Ints (`%1$d`), so Android writes them in the
 * language's own digits; the rest are Strings, as i18next stringifies values. A key whose English
 * source has an `_other` form becomes a `<plurals>`, one item per CLDR category its JSON has; each
 * language's categories are checked against CLDR's, as lint does. A language that lacks a key
 * leaves it out, so Android falls back to English, as i18next's fallbackLng does. It always writes
 * `res/resources.properties`, and once a second language exists `--check` fails until
 * `androidResources { generateLocaleConfig = true }` is on, for the per-app language picker.
 *
 * Because `Words.kt` refers to every word, lint's UnusedResources cannot see an unused one, so
 * `--check` also fails when an accessor is used nowhere in the app's Kotlin (or a resource
 * nowhere in its XML), and when an allowlisted key is missing from the extension's JSON.
 */
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';

const ROOT = join(import.meta.dir, '..');
const REPO = join(ROOT, '../..');
const RES = join(ROOT, 'app/src/main/res');
const KOTLIN = join(ROOT, 'app/src/main/kotlin');
const WORDS_KT = join(KOTLIN, 'com/thaumiccast/android/Words.kt');
const MANIFEST = join(ROOT, 'app/src/main/AndroidManifest.xml');
const GRADLE = join(ROOT, 'app/build.gradle.kts');
const SELF = 'apps/android/scripts/android-strings.ts';

/**
 * The extension's words the phone shows too, by base key (`rooms_count` takes `rooms_count_one`
 * and `rooms_count_other`). Listing a key promises its meaning is not browser-specific; a word
 * the phone says differently goes in `apps/android/locales` under a key of its own.
 */
export const SHARED_KEYS = [
  'about_version',
  'add_n_rooms',
  'add_room',
  'add_to_cast',
  'audio_head_start',
  'audio_head_start_value_off',
  'audio_option_ms',
  'auto_stop_move_failed',
  'auto_stop_source_changed',
  'auto_stop_speaker_lost',
  'auto_stop_speaker_taken_over',
  'badge_joining',
  'cancel',
  'cast_ended',
  'cast_lead_moved',
  'cast_leaves_group',
  'cast_moved_text',
  'cast_music_restarts',
  'cast_plays_everywhere',
  'cast_plays_everywhere_low_delay',
  'cast_plays_in',
  'cast_plays_in_low_delay',
  'cast_to_n_rooms',
  'castbar_lead_cast_failed',
  'castbar_lead_playback_failed',
  'dismiss',
  'error_cast_failed',
  'error_no_speakers_selected',
  'error_not_answering',
  'error_playback_failed',
  'everywhere',
  'hint_replace_source',
  'last_cast',
  'low_delay',
  'low_delay_description',
  'low_delay_enable',
  'low_delay_off',
  'low_delay_off_hint',
  'low_delay_on',
  'low_delay_on_hint',
  'mute_speaker',
  'name_set',
  'network.speakers_not_responding',
  'network.speakers_upnp_disabled',
  'next_cast_notice',
  'notice_lead_no_reply',
  'notice_lead_unreachable',
  'notice_lead_upnp_disabled',
  'onboarding.finish',
  'onboarding.next',
  'onboarding.ready.subtitle',
  'onboarding.ready.title',
  'onboarding.skip',
  'onboarding.step_of_named',
  'onboarding.step_ready',
  'onboarding.step_speakers',
  'onboarding.step_welcome',
  'onboarding.welcome.footnote',
  'onboarding.welcome.subtitle',
  'onboarding.welcome.title',
  'remove_speaker',
  'room_grouped_with',
  'room_join_failed',
  'room_joining',
  'room_left_cast',
  'room_level_now',
  'room_still_playing',
  'rooms_count',
  'save',
  'save_set',
  'set_name_required',
  'set_partial',
  'set_partial_missing',
  'set_remove',
  'set_remove_named',
  'set_removed',
  'set_rename',
  'set_rename_named',
  'sets_empty_title',
  'sets_section_title',
  'settings_title',
  'speaker_availability_in_use',
  'speaker_lead_not_answering',
  'start_casting',
  'start_ceiling_description',
  'start_ceiling_enable',
  'start_level_capped_from',
  'start_level_now_short',
  'start_level_speaker',
  'start_level_starts_at',
  'start_level_unknown',
  'starting',
  'stop_cast',
  'stop_cast_named',
  'target_speaker',
  'try_again',
  'undo',
  'volume_fixed',
  'volume_fixed_hint',
  'volume_not_known',
  'volume_speaker',
  'volume_summary_muted',
] as const;

/** The desktop app's words the phone shows too, taken as {@link SHARED_KEYS} are. */
export const DESKTOP_KEYS = [
  'onboarding.firewall.reason_3',
  'onboarding.speakers.manual_add',
  'onboarding.speakers.manual_error_generic',
  'onboarding.speakers.manual_error_invalid',
  'onboarding.speakers.manual_error_not_sonos',
  'onboarding.speakers.manual_error_unreachable',
  'onboarding.speakers.manual_ip_placeholder',
  'onboarding.speakers.manual_testing',
  'settings.add_speaker',
  'settings.introduction',
  'settings.introduction_description',
  'settings.introduction_show',
  'settings.manual_added',
  'settings.manual_speakers',
  'settings.remove_speaker_address',
] as const;

/** One source of words: a directory of `<lang>.json` files and which of their keys to take. */
export interface Source {
  /** The directory, from the repository root. */
  dir: string;
  /** The base keys to take, or `'all'`. */
  keys: readonly string[] | 'all';
}

/** The sources, the extension's shared words first. */
export const SOURCES: Source[] = [
  { dir: 'apps/extension/src/locales', keys: SHARED_KEYS },
  { dir: 'apps/desktop/src/locales', keys: DESKTOP_KEYS },
  { dir: 'apps/android/locales', keys: 'all' },
];

/** The CLDR plural categories, which are i18next's v4 suffixes and Android's quantities. */
const CATEGORIES = ['zero', 'one', 'two', 'few', 'many', 'other'] as const;
const PLURAL_SUFFIX = new RegExp(`_(${CATEGORIES.join('|')})$`);

/**
 * The slots that hold a number. They become Ints formatted with `%d`, so Android writes them in
 * the language's digits rather than as a String the caller made with `Int.toString()`.
 */
export const NUMERIC_SLOTS: ReadonlySet<string> = new Set([
  // A slot named value, start, limit or level must hold a number in every source.
  'count',
  'level',
  'limit',
  'start',
  'value',
]);

/** The number each exact category is named for, which its text may say in words. */
const EXACT: Partial<Record<string, number>> = { zero: 0, one: 1, two: 2 };

/** Kotlin's hard keywords, which a parameter name has to backtick. */
const KOTLIN_KEYWORDS = new Set(
  'as break class continue do else false for fun if in interface is null object package return super this throw true try typealias typeof val var when while'.split(
    ' ',
  ),
);

/** A locale file's contents: key to text. */
export type Locale = Record<string, string>;

/** One word, as the English source defines it. */
export interface Word {
  /** The Android resource name, `room_grouped_with`. */
  name: string;
  /** The source key it came from, without a plural suffix. */
  key: string;
  /** The source file, from the repository root, for the generated comments. */
  from: string;
  /** Whether it is a `<plurals>`. */
  plural: boolean;
  /** Its slots in argument order: `count` first, then alphabetical. */
  args: string[];
  /** Its text per language, by plural category (`''` for a plain string). */
  texts: Map<string, Map<string, string>>;
}

/**
 * Turns a resource name into its Kotlin accessor name, `room_grouped_with` to `roomGroupedWith`.
 * @param name - The resource name
 * @returns The camelCase name
 */
export function camel(name: string): string {
  return name.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase());
}

/**
 * Turns a language tag into its resource directory: `en` to `values`, `de` to `values-de`,
 * `pt-BR` to `values-b+pt+BR`.
 * @param lang - The tag, as the JSON file is named
 * @returns The directory name
 */
export function valuesDir(lang: string): string {
  if (lang === 'en') return 'values';
  const parts = lang.split(/[-_]/);
  return parts.length === 1 ? `values-${lang}` : `values-b+${parts.join('+')}`;
}

/**
 * The slots a text fills, rejecting the i18next syntax Android cannot express.
 * @param text - The text
 * @param where - The key and language, for the error
 * @returns The slot names, in order of appearance
 */
export function slots(text: string, where: string): string[] {
  if (/\$t\(/.test(text)) throw new Error(`${where}: nesting ($t) is not supported`);
  if (/<\/?\d+>/.test(text)) throw new Error(`${where}: Trans tags (<0>) are not supported`);
  // Only the whitespace Android's resource parser collapses: French typography's no-break spaces
  // (U+00A0, U+202F) survive, so they are allowed even at the ends.
  if (/^[ \t\n]|[ \t\n]$|[ \t\n]{2}/.test(text)) {
    throw new Error(`${where}: leading, trailing or doubled whitespace collapses on Android`);
  }
  const found: string[] = [];
  for (const [slot, name] of text.matchAll(/\{\{(.*?)\}\}/g)) {
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name!)) {
      throw new Error(`${where}: ${slot} is not a plain {{name}} slot`);
    }
    found.push(name!);
  }
  return found;
}

/**
 * Orders a word's slots for its arguments: `count` first, then alphabetical, so the index never
 * depends on the wording.
 * @param names - The slots, with repeats
 * @param plural - Whether the word is a plural, which always takes `count`
 * @returns The argument names
 */
export function argOrder(names: Iterable<string>, plural: boolean): string[] {
  const set = new Set(names);
  if (plural) set.add('count');
  const rest = [...set].filter((n) => n !== 'count').sort();
  return set.has('count') ? ['count', ...rest] : rest;
}

/**
 * Escapes a text for an Android string resource and turns its slots into positional arguments.
 * @param text - The source text
 * @param args - The word's arguments, in order
 * @param formatted - Whether Android runs the formatter on it (it has arguments or is a plural)
 * @returns The resource text
 */
export function escape(text: string, args: readonly string[], formatted: boolean): string {
  let out = text
    .replace(/\\/g, '\\\\')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/'/g, "\\'")
    .replace(/"/g, '\\"')
    .replace(/\n/g, '\\n')
    .replace(/\t/g, '\\t')
    .replace(/^([@?])/, '\\$1');
  if (formatted) out = out.replace(/%/g, '%%');
  return out.replace(/\{\{(\w+)\}\}/g, (_, name: string) => {
    const i = args.indexOf(name) + 1;
    return `%${i}$${NUMERIC_SLOTS.has(name) ? 'd' : 's'}`;
  });
}

/**
 * Splits a source key into its base and plural category, if the English source has the base's
 * `_other` form.
 * @param key - The key
 * @param english - The English locale it belongs to
 * @returns The base key and category (`''` when it is not a plural form)
 */
function splitKey(key: string, english: Locale): [string, string] {
  const m = PLURAL_SUFFIX.exec(key);
  if (m) {
    const base = key.slice(0, m.index);
    if (`${base}_other` in english) return [base, m[1]!];
  }
  return [key, ''];
}

/**
 * Checks a plural's forms in one language against CLDR's categories for it, as lint's
 * UnusedQuantity, MissingQuantity and ImpliedQuantity do on the generated XML.
 * @param forms - The word's texts in the language, by category
 * @param lang - The language
 * @param where - The source file and key, for the messages
 * @returns The problems that fail the build, and the ones that only warn
 */
export function pluralProblems(
  forms: ReadonlyMap<string, string>,
  lang: string,
  where: string,
): { errors: string[]; warnings: string[] } {
  const rules = new Intl.PluralRules(lang);
  const used = new Set<string>(rules.resolvedOptions().pluralCategories);
  const errors: string[] = [];
  for (const category of forms.keys()) {
    if (used.has(category)) continue;
    const note = category === 'zero' ? " (i18next's _zero works in any language)" : '';
    errors.push(
      `${where}_${category}: ${lang} has no ${category} category, so Android never shows it${note}`,
    );
  }
  // A `one` that also covers 21 (Russian) has to say which number it is.
  for (const [category, n] of Object.entries(EXACT)) {
    const text = forms.get(category);
    if (text === undefined || !used.has(category) || /\{\{count\}\}/.test(text)) continue;
    for (let i = 0; i <= 1000; i++) {
      if (i !== n && rules.select(i) === category) {
        errors.push(
          `${where}_${category}: ${lang} uses ${category} for ${i} too, so it needs {{count}}`,
        );
        break;
      }
    }
  }
  const missing = [...used].filter((c) => c !== 'other' && !forms.has(c));
  const warnings =
    missing.length > 0
      ? [`${where}: ${lang} has no ${missing.map((c) => `_${c}`).join(', ')}`]
      : [];
  return { errors, warnings };
}

/**
 * Builds the words from every source's locales, checking them.
 * @param sources - Each source's directory and its locales by language
 * @returns The words in source order, the languages, and the warnings that do not fail the build
 */
export function collect(sources: { source: Source; locales: Map<string, Locale> }[]): {
  words: Word[];
  langs: string[];
  warnings: string[];
} {
  const warnings: string[] = [];
  const words = new Map<string, Word>();
  const kotlinNames = new Map<string, string>();
  const langs = new Set<string>();
  for (const { source, locales } of sources) {
    const english = locales.get('en');
    if (!english) throw new Error(`${source.dir}: there is no en.json`);
    const wanted = source.keys === 'all' ? null : new Set(source.keys);
    const mine = new Map<string, Word>();
    for (const key of Object.keys(english)) {
      const [base, category] = splitKey(key, english);
      if (wanted && !wanted.has(base)) continue;
      let word = mine.get(base);
      if (!word) {
        const name = base.replace(/\./g, '_');
        if (!/^[a-z][a-z0-9_]*$/.test(name)) {
          throw new Error(`${source.dir}/en.json: ${base} does not make a resource name`);
        }
        const clash = words.get(name);
        if (clash) {
          throw new Error(
            `${source.dir}: ${base} and ${clash.from}'s ${clash.key} are both ${name}`,
          );
        }
        const kotlin = camel(name);
        if (KOTLIN_KEYWORDS.has(kotlin)) throw new Error(`${base} is a Kotlin keyword`);
        if (kotlinNames.has(kotlin)) {
          throw new Error(`${base} and ${kotlinNames.get(kotlin)} are both ${kotlin} in Kotlin`);
        }
        kotlinNames.set(kotlin, base);
        word = {
          name,
          key: base,
          from: `${source.dir}/en.json`,
          plural: category !== '',
          args: [],
          texts: new Map(),
        };
        mine.set(base, word);
        words.set(name, word);
      }
    }
    if (wanted) {
      const missing = [...wanted].filter((k) => !mine.has(k));
      if (missing.length > 0) {
        throw new Error(
          `${source.dir}/en.json has no ${missing.join(', ')}, which the phone shares`,
        );
      }
    }
    for (const word of mine.values()) {
      const names = Object.entries(english)
        .filter(([k]) => splitKey(k, english)[0] === word.key)
        .flatMap(([k, text]) => slots(text, `en ${k}`));
      word.args = argOrder(names, word.plural);
      if (word.args.includes('res')) throw new Error(`en ${word.key}: a slot may not be {{res}}`);
    }
    for (const [lang, locale] of locales) {
      langs.add(lang);
      for (const [key, text] of Object.entries(locale)) {
        const [base, category] = splitKey(key, english);
        if (wanted && !wanted.has(base)) continue;
        const word = mine.get(base);
        if (!word) throw new Error(`${source.dir}/${lang}.json: ${key} is not in en.json`);
        if (word.plural !== (category !== '')) {
          throw new Error(
            `${source.dir}/${lang}.json: ${key} does not match en.json's plural form`,
          );
        }
        for (const slot of slots(text, `${lang} ${key}`)) {
          if (!word.args.includes(slot)) {
            throw new Error(`${lang} ${key}: {{${slot}}} is not a slot in en.json`);
          }
        }
        const forms = word.texts.get(lang) ?? new Map<string, string>();
        forms.set(category, text);
        word.texts.set(lang, forms);
      }
    }
    for (const word of mine.values()) {
      for (const [lang, forms] of word.texts) {
        if (!word.plural) continue;
        if (!forms.has('other')) {
          throw new Error(`${source.dir}/${lang}.json: ${word.key} has no _other form`);
        }
        const found = pluralProblems(forms, lang, `${source.dir}/${lang}.json: ${word.key}`);
        if (found.errors.length > 0) throw new Error(found.errors.join('\n'));
        warnings.push(...found.warnings);
      }
    }
  }
  return {
    words: [...words.values()],
    langs: ['en', ...[...langs].filter((l) => l !== 'en').sort()],
    warnings,
  };
}

/**
 * One language's `words.xml`.
 * @param words - Every word
 * @param lang - The language
 * @param from - The source files, for the header
 * @returns The XML
 */
export function wordsXml(words: readonly Word[], lang: string, from: readonly string[]): string {
  const tools = '<resources xmlns:tools="http://schemas.android.com/tools"';
  const measured = (w: Word) =>
    !w.plural && w.args.some((a) => a !== 'count' && NUMERIC_SLOTS.has(a));
  const lines = [
    '<?xml version="1.0" encoding="utf-8"?>',
    `<!-- Generated by ${SELF} from ${from.join(' and ')}. Do not edit: run \`bun ${SELF}\`. -->`,
    lang === 'en' ? `${tools} tools:ignore="MissingTranslation">` : `${tools}>`,
  ];
  for (const word of words) {
    const forms = word.texts.get(lang);
    if (!forms) continue;
    const formatted = word.plural || word.args.length > 0;
    if (word.plural) {
      lines.push(`    <plurals name="${word.name}">`);
      for (const category of CATEGORIES) {
        const text = forms.get(category);
        if (text === undefined) continue;
        lines.push(`        <item quantity="${category}">${escape(text, word.args, true)}</item>`);
      }
      lines.push('    </plurals>');
    } else {
      const text = forms.get('')!;
      // A level or a length in ms is not a count of things, so it takes no plural forms.
      const attr =
        (!formatted && text.includes('%') ? ' formatted="false"' : '') +
        (measured(word) ? ' tools:ignore="PluralsCandidate"' : '');
      lines.push(
        `    <string name="${word.name}"${attr}>${escape(text, word.args, formatted)}</string>`,
      );
    }
  }
  lines.push('</resources>', '');
  return lines.join('\n');
}

/**
 * Quotes a source text for a KDoc line.
 * @param text - The text
 * @returns It, safe inside a comment
 */
function doc(text: string): string {
  return JSON.stringify(text).replace(/\*\//g, '*\\/');
}

/**
 * The Kotlin accessors, `Words.kt`.
 * @param words - Every word
 * @returns The Kotlin
 */
export function wordsKotlin(words: readonly Word[]): string {
  const out = [
    `// Generated by ${SELF}. Do not edit: run \`bun ${SELF}\`.`,
    'package com.thaumiccast.android',
    '',
    'import android.content.res.Resources',
    'import androidx.compose.runtime.Composable',
    'import androidx.compose.runtime.ReadOnlyComposable',
    'import androidx.compose.ui.platform.LocalResources',
    '',
    '/**',
    " * The app's words, from the shared locale JSON (see the script above). Each slot is a named",
    ' * parameter; the argument order is internal, so pass them by name.',
    ' */',
    'class Words(private val res: Resources) {',
  ];
  for (const word of words) {
    const english = word.texts.get('en')!;
    const shown = [...english.values()].map(doc).join(' / ');
    const fn = camel(word.name);
    const params = word.args
      .map(
        (a) =>
          `${KOTLIN_KEYWORDS.has(a) ? `\`${a}\`` : a}: ${NUMERIC_SLOTS.has(a) ? 'Int' : 'String'}`,
      )
      .join(', ');
    const passed = word.args.map((a) => (KOTLIN_KEYWORDS.has(a) ? `\`${a}\`` : a));
    out.push(`    /** \`${word.key}\`: ${shown}. */`);
    if (word.plural) {
      const call = [`R.plurals.${word.name}`, 'count', ...passed].join(', ');
      out.push(`    fun ${fn}(${params}): String = res.getQuantityString(${call})`);
    } else if (word.args.length > 0) {
      const call = [`R.string.${word.name}`, ...passed].join(', ');
      out.push(`    fun ${fn}(${params}): String = res.getString(${call})`);
    } else {
      out.push(`    val ${fn}: String get() = res.getString(R.string.${word.name})`);
    }
  }
  out.push(
    '}',
    '',
    '/** The words for the current configuration. */',
    '@Composable',
    '@ReadOnlyComposable',
    'fun words(): Words = Words(LocalResources.current)',
    '',
  );
  return out.join('\n');
}

/**
 * The words no code uses: an accessor read nowhere in the Kotlin, and a resource named nowhere
 * in the XML (the manifest's labels). An accessor counts only when read off a value
 * (`words.stopCast`, `Words(res).stopCast`), outside comments, so a local of the same name or a
 * comment mentioning it does not hide a dead word.
 * @param words - Every word
 * @param kotlin - The app's Kotlin, without `Words.kt`
 * @param xml - The manifest and the hand-written resources
 * @returns The unused resource names
 */
export function unused(words: readonly Word[], kotlin: string, xml: string): string[] {
  const code = kotlin.replace(/\/\*[\s\S]*?\*\//g, '').replace(/\/\/.*$/gm, '');
  return words
    .filter((w) => {
      const inKotlin = new RegExp(`\\.\\s*${camel(w.name)}\\b`).test(code);
      const inXml = xml.includes(`@${w.plural ? 'plurals' : 'string'}/${w.name}"`);
      return !inKotlin && !inXml;
    })
    .map((w) => w.name);
}

/**
 * Every file under a directory with an extension, recursively.
 * @param dir - The directory
 * @param ext - The extension, `.kt`
 * @returns The paths
 */
function filesUnder(dir: string, ext: string): string[] {
  return readdirSync(dir, { recursive: true, encoding: 'utf8' })
    .filter((f) => f.endsWith(ext))
    .map((f) => join(dir, f));
}

/** Reads the sources, writes (or checks) the outputs. */
function main(): void {
  const check = process.argv.includes('--check');
  const read = SOURCES.map((source) => {
    const dir = join(REPO, source.dir);
    const locales = new Map<string, Locale>();
    for (const file of readdirSync(dir).filter((f) => f.endsWith('.json'))) {
      locales.set(
        file.slice(0, -'.json'.length),
        JSON.parse(readFileSync(join(dir, file), 'utf8')),
      );
    }
    return { source, locales };
  });
  const { words, langs, warnings } = collect(read);
  for (const w of warnings) console.warn(w);
  const from = SOURCES.map((s) => `${s.dir}/en.json`);

  const outputs = new Map<string, string>();
  for (const lang of langs) {
    outputs.set(join(RES, valuesDir(lang), 'words.xml'), wordsXml(words, lang, from));
    if (lang !== 'en') {
      const missing = words.filter((w) => !w.texts.has(lang)).length;
      if (missing > 0)
        console.log(`${lang}: ${missing} of ${words.length} words fall back to English`);
    }
  }
  // Written even for English alone, so the per-app language picker is one switch away.
  outputs.set(join(RES, 'resources.properties'), 'unqualifiedResLocale=en\n');
  outputs.set(WORDS_KT, wordsKotlin(words));

  const kotlin = filesUnder(KOTLIN, '.kt')
    .filter((f) => f !== WORDS_KT)
    .map((f) => readFileSync(f, 'utf8'))
    .join('\n');
  const xml = [MANIFEST, ...filesUnder(RES, '.xml').filter((f) => !f.endsWith('/words.xml'))]
    .map((f) => readFileSync(f, 'utf8'))
    .join('\n');
  const idle = unused(words, kotlin, xml);
  const noLocaleConfig =
    langs.length > 1 && !/generateLocaleConfig\s*=\s*true/.test(readFileSync(GRADLE, 'utf8'))
      ? `${langs.length} languages, but ${relative(ROOT, GRADLE)} has no androidResources { generateLocaleConfig = true }`
      : null;
  const stale = filesUnder(RES, '.xml')
    .filter((f) => f.endsWith('/words.xml') && !outputs.has(f))
    .map((f) => relative(ROOT, f));

  if (check) {
    const problems = [
      ...[...outputs]
        .filter(([f, t]) => !existsSync(f) || readFileSync(f, 'utf8') !== t)
        .map(([f]) => `${relative(ROOT, f)} is out of date`),
      ...stale.map((f) => `${f} has no source language any more`),
      ...idle.map((n) => `${n} is used nowhere in the app; drop it from its source`),
      ...(noLocaleConfig ? [noLocaleConfig] : []),
    ];
    if (problems.length > 0) {
      for (const p of problems) console.error(p);
      console.error(`run bun ${SELF}`);
      process.exit(1);
    }
  } else {
    for (const [file, text] of outputs) {
      mkdirSync(dirname(file), { recursive: true });
      writeFileSync(file, text);
    }
    for (const f of stale) console.warn(`${f} has no source language any more; delete it`);
    for (const n of idle) console.warn(`${n} is used nowhere in the app; drop it from its source`);
    if (noLocaleConfig) console.warn(noLocaleConfig);
    console.log(`${words.length} words in ${langs.join(', ')}`);
  }
}

if (import.meta.main) main();
