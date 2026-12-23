import type { JSX } from 'preact';
import { useTranslation } from 'react-i18next';
import { Notice } from '@thaumic-cast/ui';
import { networkHealth } from '../state/store';

/**
 * What is wrong with the network, at the top of Cast and of Rooms.
 * @returns The Notice, or nothing while it is well
 */
export function NetworkNotice(): JSX.Element | null {
  const { t } = useTranslation();
  const { health, reason } = networkHealth.value;
  if (health !== 'degraded') return null;
  return (
    <Notice
      tone="warning"
      text={t(`network.${reason}`, { defaultValue: t('network.speakers_not_responding') })}
    />
  );
}
