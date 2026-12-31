import { useEffect } from 'preact/hooks';
import { WizardStep, DescriptionList, EmptyState, Notice } from '@thaumic-cast/ui';
import { SPEAKERS_UPNP_DISABLED } from '@thaumic-cast/protocol';
import { useTranslation } from 'react-i18next';
import { useConnectionStatus } from '../../hooks/useConnectionStatus';
import { useSonosState } from '../../hooks/useSonosState';
import { useRooms } from '../../hooks/useRooms';
import { pickerState } from '../../../lib/picker-state';

interface SpeakerStepProps {
  /** Callback when speakers are found */
  onSpeakersFound: (found: boolean) => void;
}

/**
 * Speaker discovery confirmation step.
 * Lists the rooms the companion found, one line each, as the room picker
 * names them: a Sonos group's rooms are not folded into its name.
 *
 * @param props - Component props
 * @param props.onSpeakersFound
 * @returns The rendered SpeakerStep component
 */
export function SpeakerStep({ onSpeakersFound }: SpeakerStepProps): preact.JSX.Element {
  const { t } = useTranslation();
  const { state, loading } = useSonosState();
  const rooms = useRooms(state);
  const { phase, networkHealth, networkHealthReason } = useConnectionStatus();
  const shows = pickerState({ phase, networkHealth, loading, rooms: rooms.length, chosen: true });

  useEffect(() => {
    onSpeakersFound(rooms.length > 0);
  }, [rooms.length, onSpeakersFound]);

  return (
    <WizardStep
      title={t('onboarding.speakers.title')}
      subtitle={t('onboarding.speakers.subtitle')}
      glyph="speaker"
    >
      {shows === 'loading' ? (
        <EmptyState kind="searching" body={t('onboarding.speakers.loading')} />
      ) : rooms.length > 0 ? (
        // The found rooms are checklist lines under the count, as on the desktop.
        <DescriptionList
          kind="checklist"
          rows={[
            {
              key: 'status',
              state: 'connected',
              text: t('onboarding.speakers.found', { count: rooms.length }),
            },
            ...rooms.map((room) => ({
              key: room.id,
              state: 'connected' as const,
              text: room.name,
            })),
          ]}
        />
      ) : (
        // With UPnP off the speakers answered, with a refusal.
        <Notice
          tone="warning"
          text={t(
            networkHealthReason === SPEAKERS_UPNP_DISABLED
              ? 'network.speakers_upnp_disabled'
              : 'onboarding.speakers.none_found',
          )}
        />
      )}
    </WizardStep>
  );
}
