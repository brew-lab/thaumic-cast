import { useEffect, useState } from 'preact/hooks';
import { useTranslation } from 'react-i18next';
import type { JSX } from 'preact';
import { getPlatform, type Platform } from '../state/store';
import styles from './EngineTooOld.module.css';

/**
 * Shown in place of the app when the system's web engine is below the desktop's floor
 * (lib/engine-floor.ts), so the user gets a way out instead of a broken window.
 *
 * A bare heading and paragraph, not an EmptyState: Safari 15.0 to 15.3 (macOS 12.0 to 12.2)
 * have no `@layer` and drop every layered style, the tokens and the design system's included.
 * Unstyled, these still read as a message; the EmptyState's mark would fill the window.
 * @returns The rendered view
 */
export function EngineTooOld(): JSX.Element {
  const { t } = useTranslation();
  const [platform, setPlatform] = useState<Platform | null>(null);

  useEffect(() => {
    getPlatform()
      .then(setPlatform)
      .catch(() => setPlatform('unknown'));
  }, []);

  // Only macOS can really get here (Safari updates are optional); unknown takes its copy.
  const platformKey = platform === 'unknown' ? 'macos' : platform;

  return (
    <main class={styles.root}>
      <h1 class={styles.title}>{t('engine_floor.title')}</h1>
      {platformKey && <p class={styles.body}>{t(`engine_floor.body_${platformKey}`)}</p>}
    </main>
  );
}
