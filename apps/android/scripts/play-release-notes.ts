/**
 * Prints Google Play's "What's new" text for the app's current version, from the titles of its
 * CHANGELOG.md entries. The release workflow sends it with the app bundle.
 *
 * Usage: `bun apps/android/scripts/play-release-notes.ts`
 *
 * @module play-release-notes
 */

import { readFileSync } from 'node:fs';
import { join } from 'node:path';

/** Google Play's limit on the notes, in characters, for each language. */
export const MAX_LENGTH = 500;

/** The last line when some changes do not fit, or none is listed. */
const MORE = '• Smaller fixes and improvements';

/**
 * The notes for `version`: one line for each change, new features first, as many as fit.
 *
 * @param changelog - The text of the app's CHANGELOG.md, as Changesets writes it
 * @param version - The version to describe
 * @returns The notes, at most {@link MAX_LENGTH} characters
 * @throws {Error} If the changelog has no section for the version
 */
export function playReleaseNotes(changelog: string, version: string): string {
  const section = changelog.split(/^## /m).find((part) => part.split('\n', 1)[0] === version);
  if (section === undefined) throw new Error(`CHANGELOG.md has no section for ${version}`);

  // An entry's first line: links and thanks, " - ", then the changeset's title.
  const lines = [...section.matchAll(/^- .*?\b(feat|fix|perf)(?:\([^)]*\))?!?: (.+)$/gm)]
    .sort(([, a], [, b]) => Number(b === 'feat') - Number(a === 'feat'))
    .map(([, , title]) => `• ${title[0].toUpperCase()}${title.slice(1)}`);

  if (lines.length > 0 && lines.join('\n').length <= MAX_LENGTH) return lines.join('\n');
  while ([...lines, MORE].join('\n').length > MAX_LENGTH) lines.pop();
  return [...lines, MORE].join('\n');
}

if (import.meta.main) {
  const app = join(import.meta.dirname, '..');
  const { version } = JSON.parse(readFileSync(join(app, 'package.json'), 'utf8')) as {
    version: string;
  };
  process.stdout.write(
    `${playReleaseNotes(readFileSync(join(app, 'CHANGELOG.md'), 'utf8'), version)}\n`,
  );
}
