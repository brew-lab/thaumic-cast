/** Words chosen by a rule, to be translated where they are shown. */
export interface Words {
  /** The string's key. */
  key: string;
  /** Its values; a list of names is joined ("Kitchen and Office"). */
  params?: Record<string, string | number | readonly string[]>;
}

/** Translates a key with its values. */
export type Translate = (key: string, params?: Record<string, unknown>) => string;

/**
 * Makes the function that joins names into a list, as a language does.
 * @param language - The language
 * @returns Joins names: "Kitchen", "Kitchen and Patio", "Kitchen, Patio and Study"
 */
export function listFormat(language: string): (names: readonly string[]) => string {
  const format = new Intl.ListFormat(language, { style: 'long', type: 'conjunction' });
  return (names) => format.format(names);
}

/**
 * Translates words chosen by a rule.
 * @param words - The words
 * @param t - Translates a key
 * @param list - Joins names into a list
 * @returns The text
 */
export function sayWords(
  words: Words,
  t: Translate,
  list: (names: readonly string[]) => string,
): string {
  const { key, params = {} } = words;
  const values = Object.entries(params).map(([name, value]) => [
    name,
    typeof value === 'object' ? list(value) : value,
  ]);
  return t(key, Object.fromEntries(values));
}

/**
 * Joins sentences, each with a full stop before the next: many of the shared strings leave
 * theirs out.
 * @param sentences - The sentences, translated
 * @returns The text
 */
export const joinSentences = (sentences: readonly string[]): string =>
  sentences
    .map((text, i) => (i < sentences.length - 1 && !/[.!?…]$/.test(text) ? `${text}.` : text))
    .join(' ');
