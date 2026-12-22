import { describe, expect, it } from 'bun:test';
import { MAX_LENGTH, playReleaseNotes } from './play-release-notes';

const entry = (title: string): string =>
  `- [#1](https://x/pull/1) [\`abc\`](https://x/commit/abc) Thanks [@a](https://x/a)! - ${title}\n\n  Longer words: fix(x): not a title.\n`;
const changelog = (...entries: string[]): string =>
  `# app\n\n## 0.2.0\n\n### Patch Changes\n\n${entries.join('\n')}\n## 0.1.0\n\n${entry('feat: old')}`;

describe('Play release notes', () => {
  it('should list the titles of the version only, features first', () => {
    const text = changelog(entry('fix(core): mend it'), entry('feat(android): add it'));
    expect(playReleaseNotes(text, '0.2.0')).toBe('• Add it\n• Mend it');
  });

  it('should drop whole lines to stay within the limit, and say there is more', () => {
    const text = changelog(...Array.from({ length: 20 }, () => entry(`fix: ${'a'.repeat(60)}`)));
    const notes = playReleaseNotes(text, '0.2.0');
    expect(notes.length).toBeLessThanOrEqual(MAX_LENGTH);
    expect(notes.endsWith('\n• Smaller fixes and improvements')).toBe(true);
  });

  it('should still say something when only dependencies changed', () => {
    const text = changelog('- Updated dependencies [abc]:\n  - @thaumic-cast/core@1.0.0\n');
    expect(playReleaseNotes(text, '0.2.0')).toBe('• Smaller fixes and improvements');
  });

  it('should reject a version the changelog does not have', () => {
    expect(() => playReleaseNotes(changelog(), '0.3.0')).toThrow('0.3.0');
  });
});
