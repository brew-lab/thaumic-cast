import type { JSX } from 'preact';
import { useMemo, useState } from 'preact/hooks';
import { useTranslation } from 'react-i18next';
import { EmptyState, Notice, OptionsShell, Toast } from '@thaumic-cast/ui';
import { ServerSection } from './components/ServerSection';
import { AudioSection } from './components/AudioSection';
import { AppearanceSection } from './components/AppearanceSection';
import { LanguageSection } from './components/LanguageSection';
import { AdvancedSection } from './components/AdvancedSection';
import { AboutSection } from './components/AboutSection';
import { SetsSection } from './components/SetsSection';
import { ResetSection } from './components/ResetSection';
import { useSavedSets } from './hooks/useSavedSets';
import type { RemovedSet } from '../lib/room-sets';
import { useExtensionSettings } from './hooks/useExtensionSettings';
import { useCodecSupport } from './hooks/useCodecSupport';
import { useActiveCasts } from '../popup/hooks/useActiveCasts';
import { useConnectionStatus } from '../popup/hooks/useConnectionStatus';
import { resolveAudio } from '../lib/audio-resolver';
import { companionCapability } from '../lib/capture-capability';
import { hasLanguageChoice } from '../lib/i18n';
import { castKeepsOldSettings, nextCastSettings } from '../lib/next-cast';

/**
 * The options page (DESIGN.md L-page): the OptionsShell with its sections in the drawing's
 * order (Appearance, Language while there is a choice, Companion, Audio, Finer points, Saved
 * sets, Reset, About). A failed load or save is one danger Notice for the page, said once and
 * cleared by the next good save; loading shows its words in place of the sections. The bar
 * at the page's end holds the Toast after a removed set, and says when a change waits for the
 * next cast (DESIGN.md §11 call 103).
 * @returns The options page element
 */
export function Options(): JSX.Element {
  const { t } = useTranslation();
  const { settings, updateSettings, loading: settingsLoading, error } = useExtensionSettings();
  const { codecSupport, loading: codecLoading } = useCodecSupport();
  const saved = useSavedSets();
  // The Toast after a removed set (M-toast): one at a time, never timed; Undo puts it back.
  const [removed, setRemoved] = useState<RemovedSet | null>(null);
  const connection = useConnectionStatus();
  const companion = useMemo(
    () => ({ companionAudio: connection.companionAudio ?? null, appType: connection.appType }),
    [connection.companionAudio, connection.appType],
  );
  // Nothing is known about a companion that is not connected, whatever the
  // last one said
  const connected = connection.phase === 'connected';
  const { browserCapture, lowDelay } = companionCapability({
    connected,
    appType: connection.appType,
    browserCapture: connection.browserCapture,
    companionAudio: connection.companionAudio,
  });
  // Keyed on the answers, as the connection's state comes anew with every change of a speaker's
  const capability = useMemo(() => ({ browserCapture, lowDelay }), [browserCapture, lowDelay]);

  // Resolve the settings exactly as a cast would
  const resolved = useMemo(() => {
    if (codecLoading || codecSupport.availableCodecs.length === 0) return null;
    try {
      return resolveAudio(settings, codecSupport, capability);
    } catch {
      return null;
    }
  }, [settings, codecSupport, codecLoading, capability]);

  const { casts } = useActiveCasts();
  // Until they have loaded, the settings are the defaults.
  const next = settingsLoading || !resolved ? null : nextCastSettings(settings, resolved.config);
  const changeWaits = next !== null && casts.some((cast) => castKeepsOldSettings(cast, next));

  return (
    <OptionsShell
      title={t('settings_title')}
      busy={settingsLoading}
      notice={error && <Notice kind="banner" tone="danger" text={error} />}
      toast={
        removed && (
          <Toast
            text={t('set_removed', { name: removed.set.name })}
            action={{
              label: t('undo'),
              onAction: async () => {
                await saved.restore(removed);
                setRemoved(null);
              },
            }}
            onDismiss={() => setRemoved(null)}
            dismissLabel={t('dismiss')}
          />
        )
      }
      bar={
        changeWaits && <Notice tone="info" text={t('next_cast_notice', { count: casts.length })} />
      }
    >
      {settingsLoading ? (
        <EmptyState kind="searching" body={t('loading_settings')} />
      ) : (
        <>
          <AppearanceSection settings={settings} onUpdate={updateSettings} />

          {hasLanguageChoice() && <LanguageSection settings={settings} onUpdate={updateSettings} />}

          <ServerSection settings={settings} onUpdate={updateSettings} />

          <AudioSection
            settings={settings}
            onUpdate={updateSettings}
            codecSupport={codecSupport}
            codecLoading={codecLoading}
            resolved={resolved}
            companion={companion}
          />

          <AdvancedSection
            settings={settings}
            onUpdate={updateSettings}
            appType={connected ? connection.appType : null}
            capability={capability}
            lowDelayBlocked={resolved?.lowDelayBlocked ?? null}
            videoSyncBlocked={resolved?.videoSyncBlocked ?? null}
          />

          <SetsSection saved={saved} onRemoved={setRemoved} onChange={() => setRemoved(null)} />

          <ResetSection settings={settings} onUpdate={updateSettings} />

          <AboutSection connection={connection} />
        </>
      )}
    </OptionsShell>
  );
}
