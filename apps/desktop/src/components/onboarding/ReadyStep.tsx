import { useEffect, useState } from 'preact/hooks';
import { WizardStep, Card, Switch } from '@thaumic-cast/ui';
import { useTranslation } from 'react-i18next';
import { canCastApps } from '../../state/cast';
import { getAutostartEnabled, setAutostartEnabled } from '../../state/store';
import styles from './ReadyStep.module.css';

/**
 * Final onboarding step: the autostart toggle and what to expect.
 *
 * @returns The rendered ReadyStep component
 */
export function ReadyStep(): preact.JSX.Element {
  const { t } = useTranslation();
  const [autostartEnabled, setAutostartState] = useState(true);

  useEffect(() => {
    getAutostartEnabled().then(setAutostartState);
  }, []);

  const handleAutostartChange = async (enabled: boolean) => {
    setAutostartState(enabled);
    await setAutostartEnabled(enabled);
  };

  return (
    <WizardStep
      title={t('onboarding.ready.title')}
      subtitle={
        canCastApps.value ? t('onboarding.ready.subtitle_apps') : t('onboarding.ready.subtitle')
      }
      glyph="check"
    >
      <Card>
        <Switch
          label={t('onboarding.ready.autostart_label')}
          description={t('onboarding.ready.autostart_description')}
          checked={autostartEnabled}
          onChange={handleAutostartChange}
        />
      </Card>

      <Card title={t('onboarding.ready.performance_title')} level={3}>
        <p className={styles.sectionBody}>{t('onboarding.ready.performance_body')}</p>
      </Card>
    </WizardStep>
  );
}
