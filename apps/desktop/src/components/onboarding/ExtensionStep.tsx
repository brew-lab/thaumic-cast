import { useEffect } from 'preact/hooks';
import { open } from '@tauri-apps/plugin-shell';
import { WizardStep, Button, Cluster, DescriptionList, useAnnouncer } from '@thaumic-cast/ui';
import { useTranslation } from 'react-i18next';
import { DOWNLOAD_URL } from '@thaumic-cast/shared';
import clsx from 'clsx';
import { canCastApps } from '../../state/cast';
import { stats, fetchStats } from '../../state/store';
import styles from './ExtensionStep.module.css';

const CHROME_STORE_URL =
  'https://chromewebstore.google.com/detail/hpemmkbecklfacogdidaoncjmfadgedm';

/** How often the core is asked whether the extension has connected (ms). */
const ASK_EVERY_MS = 2000;

const hasConnected = (): boolean => (stats.value?.connectionCount ?? 0) > 0;

/**
 * Extension installation guide step: what it is, how to get it, and whether it has connected.
 * Where apps can be cast it is optional, and says so, and nothing is waited for.
 *
 * @returns The rendered ExtensionStep component
 */
export function ExtensionStep(): preact.JSX.Element {
  const { t } = useTranslation();
  const { say } = useAnnouncer();
  const optional = canCastApps.value;
  const connected = hasConnected();

  useEffect(() => {
    let mounted = true;
    // Unknown until the first answer: what was so when the step opened is there to be read.
    let before: boolean | null = null;
    const ask = async (): Promise<void> => {
      await fetchStats();
      if (!mounted) return;
      const now = hasConnected();
      if (before === false && now) say(t('onboarding.extension.connected'));
      before = now;
    };
    ask();
    const timer = setInterval(ask, ASK_EVERY_MS);
    return () => {
      mounted = false;
      clearInterval(timer);
    };
  }, [say, t]);

  const handleOpenStore = () => {
    open(CHROME_STORE_URL);
  };

  const handleOpenManual = () => {
    open(`${DOWNLOAD_URL}#step-ext`);
  };

  return (
    <WizardStep
      title={t('onboarding.extension.title')}
      subtitle={
        optional ? t('onboarding.extension.subtitle_apps') : t('onboarding.extension.subtitle')
      }
      glyph="puzzle"
    >
      <p className={styles.body}>
        {optional ? t('onboarding.extension.body_apps') : t('onboarding.extension.body')}
      </p>

      {/* Carry on is the step's one filled action; the store is the usual way, so tonal. */}
      <Cluster>
        <Button size="md" icon="external" onClick={handleOpenStore}>
          {t('onboarding.extension.chrome_link')}
        </Button>
        <Button size="md" kind="outline" icon="external" onClick={handleOpenManual}>
          {t('onboarding.extension.manual_link')}
        </Button>
      </Cluster>

      {/* After the buttons, so nothing under the pointer moves when it appears. */}
      {(connected || !optional) && (
        <DescriptionList
          kind="checklist"
          rows={[
            {
              key: 'status',
              state: connected ? 'connected' : 'checking',
              text: connected
                ? t('onboarding.extension.connected')
                : t('onboarding.extension.checking'),
            },
          ]}
        />
      )}

      {/* Untrue once it has connected; its room is kept, so a scrolled page does not shift. */}
      {!optional && (
        <p className={clsx(styles.skipHint, connected && styles.unsaid)}>
          {t('onboarding.extension.skip_hint')}
        </p>
      )}
    </WizardStep>
  );
}
