import type { JSX } from 'preact';
import { useCallback, useEffect, useState } from 'preact/hooks';
import { useTranslation } from 'react-i18next';
import type { AppType } from '@thaumic-cast/protocol';
import { SettingsRow, SettingsSection, Slider, Switch } from '@thaumic-cast/ui';
import type { CompanionCapability, LowDelayBlock } from '../../lib/audio-resolver';
import { detectBrowserExecutable } from '../../lib/browser-detect';
import { captureToggleState } from '../../lib/capture-capability';
import { isWindowsPlatform, type ExtensionSettings } from '../../lib/settings';
import { hasVideoSyncHostAccess, requestVideoSyncHostAccess } from '../../lib/video-sync-access';
import type { VideoSyncBlock } from '../../lib/video-sync-block';

interface AdvancedSectionProps {
  settings: ExtensionSettings;
  onUpdate: (partial: Partial<ExtensionSettings>) => Promise<void>;
  /** Which companion is connected; null when none is, or it does not say. */
  appType: AppType | null;
  /** What the connected companion can do. */
  capability: CompanionCapability;
  /** What keeps low delay from the next cast; null when nothing does, or it is unknown. */
  lowDelayBlocked: LowDelayBlock | null;
  /** What keeps video sync from the next cast; null when nothing does, or it is unknown. */
  videoSyncBlocked: VideoSyncBlock | null;
}

/** What the low delay Switch says while something keeps it from the next cast. */
const LOW_DELAY_NOTES: Record<LowDelayBlock, string> = {
  companion: 'low_delay_needs_companion',
  format: 'low_delay_needs_pcm',
};

/** What the video sync Switch says while something keeps it from the next cast. */
const VIDEO_SYNC_NOTES: Record<VideoSyncBlock, string> = {
  'browser-capture': 'not_used_browser_capture',
  'pcm-only': 'video_sync_needs_pcm',
};

/** Browser capture requires WASAPI (Windows only). */
const isWindows = isWindowsPlatform();

/**
 * Settings › Finer points: the start level limit first ("Start no louder than", with its Slider
 * while it is on), then browser-wide capture, above what it switches off, then video sync, low
 * delay and keeping the tab awake. A control that cannot act is disabled and says why: video sync
 * and low delay for a cast that cannot have them, keeping the tab awake under browser-wide
 * capture, and browser-wide capture in a browser, or against a companion, that rules it out.
 * @param props - Component props
 * @param props.settings - Current extension settings
 * @param props.onUpdate - Callback to update settings
 * @param props.appType - Which companion is connected
 * @param props.capability - What the connected companion can do
 * @param props.lowDelayBlocked - What keeps low delay from the next cast
 * @param props.videoSyncBlocked - What keeps video sync from the next cast
 * @returns The advanced section element
 */
export function AdvancedSection({
  settings,
  onUpdate,
  appType,
  capability,
  lowDelayBlocked,
  videoSyncBlocked,
}: AdvancedSectionProps): JSX.Element {
  const { t } = useTranslation();

  const browserWide = settings.captureMode === 'browser';
  const captureToggle = captureToggleState(
    settings.captureMode,
    appType,
    capability,
    detectBrowserExecutable() !== undefined,
  );

  // Video sync works inside each site's player, which needs the all-sites
  // permission: asked for when it is turned on (the click is the gesture the
  // prompt needs). Without it the setting stays off, or, when it was on
  // before the grant was needed or was withdrawn, a note says so.
  const [videoSyncNeedsAccess, setVideoSyncNeedsAccess] = useState(false);
  useEffect(() => {
    if (!settings.videoSyncEnabled) return;
    let live = true;
    void hasVideoSyncHostAccess().then((ok) => {
      if (live) setVideoSyncNeedsAccess(!ok);
    });
    return () => {
      live = false;
    };
  }, [settings.videoSyncEnabled]);

  // What stops every cast comes before what one click here puts right.
  const videoSyncNote = videoSyncBlocked
    ? VIDEO_SYNC_NOTES[videoSyncBlocked]
    : videoSyncNeedsAccess
      ? 'video_sync_needs_access'
      : undefined;

  const handleVideoSyncToggle = useCallback(async () => {
    if (settings.videoSyncEnabled) {
      setVideoSyncNeedsAccess(false);
      await onUpdate({ videoSyncEnabled: false });
      return;
    }
    const granted = await requestVideoSyncHostAccess();
    setVideoSyncNeedsAccess(!granted);
    if (granted) await onUpdate({ videoSyncEnabled: true });
  }, [settings.videoSyncEnabled, onUpdate]);

  // Turning it on is asking for it, so the button beside Cast starts from on.
  const handleLowDelayToggle = useCallback(async () => {
    await onUpdate({ lowDelay: !settings.lowDelay, lowDelayChosen: true });
  }, [settings.lowDelay, onUpdate]);

  const handleKeepTabAudibleToggle = useCallback(async () => {
    await onUpdate({ keepTabAudible: !settings.keepTabAudible });
  }, [settings.keepTabAudible, onUpdate]);

  const handleStartCeilingToggle = useCallback(async () => {
    await onUpdate({ startCeilingEnabled: !settings.startCeilingEnabled });
  }, [settings.startCeilingEnabled, onUpdate]);

  // The Slider moves at once; the limit is saved when the change is committed, not on every step.
  const [ceiling, setCeiling] = useState(settings.startCeiling);
  useEffect(() => setCeiling(settings.startCeiling), [settings.startCeiling]);
  const handleStartCeilingCommit = useCallback(
    async (level: number) => {
      await onUpdate({ startCeiling: level });
    },
    [onUpdate],
  );

  const handleCaptureModeToggle = useCallback(async () => {
    await onUpdate({ captureMode: settings.captureMode === 'browser' ? 'tab' : 'browser' });
  }, [settings.captureMode, onUpdate]);

  return (
    <SettingsSection title={t('advanced_section_title')}>
      <SettingsRow
        control={
          <Switch
            label={t('start_ceiling_enable')}
            description={t('start_ceiling_description')}
            checked={settings.startCeilingEnabled}
            onChange={handleStartCeilingToggle}
          />
        }
        detail={
          settings.startCeilingEnabled && (
            <Slider
              label={t('start_ceiling_enable')}
              min={0}
              max={100}
              value={ceiling}
              onChange={setCeiling}
              onCommit={handleStartCeilingCommit}
              readout={3}
            />
          )
        }
      />

      {isWindows && captureToggle.visible && (
        <Switch
          label={t('capture_mode_browser_enable')}
          description={t('capture_mode_browser_description')}
          note={
            captureToggle.noteKeys.length > 0
              ? captureToggle.noteKeys.map((key) => t(key)).join(' ')
              : undefined
          }
          checked={browserWide}
          onChange={handleCaptureModeToggle}
          disabled={captureToggle.disabled}
        />
      )}

      <Switch
        label={t('video_sync_enable')}
        description={t('video_sync_description')}
        note={videoSyncNote && t(videoSyncNote)}
        checked={settings.videoSyncEnabled}
        onChange={handleVideoSyncToggle}
        disabled={videoSyncBlocked !== null}
      />

      <Switch
        label={t('low_delay_enable')}
        description={t('low_delay_description')}
        note={lowDelayBlocked ? t(LOW_DELAY_NOTES[lowDelayBlocked]) : undefined}
        checked={settings.lowDelay}
        onChange={handleLowDelayToggle}
        disabled={lowDelayBlocked !== null}
      />

      <Switch
        label={t('keep_tab_audible_enable')}
        description={t('keep_tab_audible_description')}
        note={browserWide ? t('not_used_browser_capture') : undefined}
        checked={settings.keepTabAudible}
        onChange={handleKeepTabAudibleToggle}
        disabled={browserWide}
      />
    </SettingsSection>
  );
}
