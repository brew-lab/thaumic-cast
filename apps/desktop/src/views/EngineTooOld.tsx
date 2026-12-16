import { useEffect, useState } from 'preact/hooks';
import { useTranslation } from 'react-i18next';
import { EmptyState } from '@thaumic-cast/ui';
import { getPlatform, type Platform } from '../state/store';
import styles from './EngineTooOld.module.css';

/**
 * Shown in place of the app when the system's web engine is below the desktop's floor
 * (lib/engine-floor.ts), so the user gets a way out instead of a broken window. An
 * EmptyState, because its styles need nothing above Safari 15.
 * @returns The rendered view
 */
export function EngineTooOld() {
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
      <EmptyState
        level={1}
        title={t('engine_floor.title')}
        body={platformKey ? t(`engine_floor.body_${platformKey}`) : undefined}
      />
    </main>
  );
}
