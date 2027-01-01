import { useCallback, useEffect, useState } from 'preact/hooks';
import { useLocation } from 'wouter-preact';
import {
  getAutostartEnabled,
  setAutostartEnabled,
  getManualSpeakerIps,
  removeManualSpeakerIp,
  clearSpeakerNotices,
  setShowDiagnostics,
  showDiagnostics,
  getSpeakerMonitor,
  setSpeakerMonitor,
  getHeadStart,
  setHeadStart,
  getDriftCompensation,
  setDriftCompensation,
  getSpeakerSettingDefaults,
  type DriftCompensationSetting,
  type HeadStartSetting,
  type SpeakerMonitorSetting,
} from '../state/store';
import { canCastApps, lowDelay, setLowDelay, setStartLimit, startLimit } from '../state/cast';
import { HEAD_START_STEP_MS } from '../lib/speaker-notices';
import { driftModeForToggle, driftToggleState } from '../lib/drift-setting';
import { speakerMonitorOverrideKey } from '../lib/speaker-monitor-setting';
import { useTranslation } from 'react-i18next';
import { getVersion } from '@tauri-apps/api/app';
import { open } from '@tauri-apps/plugin-shell';
import {
  AddressField,
  Button,
  DescriptionList,
  Dialog,
  PageHeader,
  SegmentedControl,
  Select,
  SettingsRow,
  SettingsSection,
  Slider,
  Switch,
  type AddressResult,
} from '@thaumic-cast/ui';
import { HEAD_START_MS_MAX, PROTOCOL_VERSION } from '@thaumic-cast/protocol';
import { createLogger, DOWNLOAD_URL, PRIVACY_URL } from '@thaumic-cast/shared';
import { useCastsKeepingSettings } from '../hooks/useCastsKeepingSettings';
import i18n, { resources, SupportedLocale } from '../lib/i18n';
import { hasLanguageChoice } from '../lib/language-choice';
import { type ThemeMode, getTheme, saveTheme, applyTheme } from '../lib/theme';
import { addManualSpeaker, getSpeakerErrorMessage } from '../lib/manual-speaker';
import {
  isAtDefaults,
  resetSettings,
  type ResettableSettings,
  type SpeakerSettingDefaults,
} from '../lib/settings-reset';
import { restartOnboarding } from '../lib/onboarding';

const log = createLogger('Settings');

/** Language display names */
const LANGUAGE_NAMES: Record<SupportedLocale, string> = {
  en: 'English',
};

/**
 * Settings page.
 *
 * Allows users to configure app preferences:
 * - Autostart on login
 * - Language selection, once there is more than one language
 * - Theme (auto/light/dark)
 * - Start no louder than and low delay, where apps can be cast from here
 * - Speaker monitoring, the speaker head start, clock drift correction, Show
 *   diagnostics and speakers added by IP address
 * - Reset all settings, which asks first in a Dialog, as Disconnect does, and puts
 *   every setting above back to its default except the speakers added by IP address
 * - About: the versions, Check for updates, Show again for the onboarding and the
 *   privacy policy
 * @returns The rendered Settings page
 */
export function Settings() {
  const { t } = useTranslation();
  const [, navigate] = useLocation();
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const [speakerMonitor, setSpeakerMonitorState] = useState<SpeakerMonitorSetting | null>(null);
  const [headStart, setHeadStartState] = useState<HeadStartSetting | null>(null);
  const [drift, setDriftState] = useState<DriftCompensationSetting | null>(null);
  const [currentLanguage, setCurrentLanguage] = useState<SupportedLocale>(
    i18n.language as SupportedLocale,
  );
  const [currentTheme, setCurrentTheme] = useState<ThemeMode>(getTheme);
  const [defaults, setDefaults] = useState<SpeakerSettingDefaults | null>(null);
  const [confirmReset, setConfirmReset] = useState(false);

  // Manual speaker state
  const [manualIps, setManualIps] = useState<string[]>([]);
  const [removingIp, setRemovingIp] = useState<string | null>(null);

  // App version for the About section
  const [appVersion, setAppVersion] = useState<string>('');

  const [speakerIp, setSpeakerIp] = useState('');

  const handleAddSpeaker = useCallback(
    async (ip: string): Promise<AddressResult> => {
      const outcome = await addManualSpeaker(ip);
      if (!outcome.ok) return { ok: false, error: getSpeakerErrorMessage(outcome.code, t) };
      // Prevent duplicates in UI (backend also prevents, but avoid UI flicker)
      setManualIps((prev) => (prev.includes(outcome.ip) ? prev : [...prev, outcome.ip]));
      return { ok: true, said: t('settings.manual_added', { address: outcome.ip }) };
    },
    [t],
  );

  useEffect(() => {
    getAutostartEnabled()
      .then(setAutostart)
      .catch(() => setAutostart(false));

    getManualSpeakerIps()
      .then(setManualIps)
      .catch(() => setManualIps([]));

    getSpeakerMonitor()
      .then(setSpeakerMonitorState)
      .catch((error) => log.error('Failed to read speaker monitoring setting:', error));

    getHeadStart()
      .then(setHeadStartState)
      .catch((error) => log.error('Failed to read the speaker head start setting:', error));

    getDriftCompensation()
      .then(setDriftState)
      .catch((error) => log.error('Failed to read the drift correction setting:', error));

    getSpeakerSettingDefaults()
      .then(setDefaults)
      .catch((error) => log.error('Failed to read the speaker settings defaults:', error));

    getVersion()
      .then(setAppVersion)
      .catch(() => setAppVersion(''));
  }, []);

  const handleCheckForUpdates = useCallback(() => {
    open(DOWNLOAD_URL);
  }, []);

  // The onboarding replaces the window at once; it ends on the first page, as on a first run.
  const handleShowIntroduction = useCallback(() => {
    navigate('/');
    restartOnboarding();
  }, [navigate]);

  const handleRemoveSpeaker = useCallback(async (ip: string) => {
    setRemovingIp(ip);
    try {
      await removeManualSpeakerIp(ip);
      setManualIps((prev) => prev.filter((i) => i !== ip));
      // Backend automatically triggers topology refresh; Rooms view updates via event listener
    } catch (error) {
      log.error('Failed to remove speaker:', error);
      // Refresh from backend to restore consistent state
      getManualSpeakerIps()
        .then(setManualIps)
        .catch(() => {});
    } finally {
      setRemovingIp(null);
    }
  }, []);

  const handleAutostartChange = async (enabled: boolean) => {
    try {
      await setAutostartEnabled(enabled);
      setAutostart(enabled);
    } catch (error) {
      log.error('Failed to set autostart:', error);
    }
  };

  const handleSpeakerMonitorChange = async (enabled: boolean) => {
    try {
      const setting = await setSpeakerMonitor(enabled);
      setSpeakerMonitorState(setting);
      // No more reports will replace the notices showing, so drop them now.
      if (!(setting.envOverride ?? setting.enabled)) clearSpeakerNotices();
    } catch (error) {
      log.error('Failed to set speaker monitoring:', error);
      getSpeakerMonitor()
        .then(setSpeakerMonitorState)
        .catch(() => {});
    }
  };

  // The Slider has moved there already, and may be moving again by the time this is saved.
  const handleHeadStartCommit = async (ms: number) => {
    try {
      await setHeadStart(ms);
    } catch (error) {
      log.error('Failed to set the speaker head start:', error);
      // Re-read so the Slider stops showing a value that was not saved.
      getHeadStart()
        .then(setHeadStartState)
        .catch(() => {});
    }
  };

  const handleDriftChange = async (checked: boolean) => {
    try {
      setDriftState(await setDriftCompensation(driftModeForToggle(checked)));
    } catch (error) {
      log.error('Failed to set drift correction:', error);
      // Re-read so the toggle stops showing a value that was not saved.
      getDriftCompensation()
        .then(setDriftState)
        .catch(() => {});
    }
  };

  const handleLanguageChange = (locale: SupportedLocale) => {
    i18n.changeLanguage(locale);
    setCurrentLanguage(locale);
  };

  const handleThemeChange = (theme: ThemeMode) => {
    applyTheme(theme);
    saveTheme(theme);
    setCurrentTheme(theme);
  };

  // What a reset puts back, once every value has loaded (C-section's Reset).
  const resettable: ResettableSettings | null =
    autostart !== null && speakerMonitor && headStart && drift
      ? {
          autostart,
          theme: currentTheme,
          diagnostics: showDiagnostics.value,
          startLimit: startLimit.value,
          lowDelay: lowDelay.value,
          speakerMonitor,
          headStart,
          drift,
        }
      : null;
  const canReset = resettable !== null && defaults !== null && !isAtDefaults(resettable, defaults);

  const handleReset = async (): Promise<void> => {
    if (!resettable || !defaults) return;
    try {
      const next = await resetSettings(resettable, defaults, {
        setAutostart: setAutostartEnabled,
        setTheme: (theme) => {
          applyTheme(theme);
          saveTheme(theme);
        },
        setDiagnostics: setShowDiagnostics,
        setStartLimit,
        setLowDelay,
        setSpeakerMonitor,
        setHeadStart,
        setDrift: setDriftCompensation,
      });
      setAutostart(next.autostart);
      setCurrentTheme(next.theme);
      setSpeakerMonitorState(next.speakerMonitor);
      setHeadStartState(next.headStart);
      setDriftState(next.drift);
    } catch (error) {
      log.error('Failed to reset the settings:', error);
      // Re-read so every control shows what was saved; the Dialog shows Try again.
      setCurrentTheme(getTheme());
      getAutostartEnabled()
        .then(setAutostart)
        .catch(() => {});
      getSpeakerMonitor()
        .then(setSpeakerMonitorState)
        .catch(() => {});
      getHeadStart()
        .then(setHeadStartState)
        .catch(() => {});
      getDriftCompensation()
        .then(setDriftState)
        .catch(() => {});
      throw error;
    }
  };

  const limit = startLimit.value;
  const availableLanguages = Object.keys(resources) as SupportedLocale[];
  const headStartMs = headStart?.envOverride ?? headStart?.ms ?? null;
  // A value set by hand may stand between two steps: finer ones let the handle stand by it.
  const headStartStep = (headStartMs ?? 0) % HEAD_START_STEP_MS === 0 ? HEAD_START_STEP_MS : 50;
  const monitorOn = speakerMonitor ? (speakerMonitor.envOverride ?? speakerMonitor.enabled) : null;
  const monitorOverrideKey = speakerMonitorOverrideKey(speakerMonitor);
  const driftToggle = driftToggleState(drift, monitorOn);
  const driftOn = drift && speakerMonitor ? driftToggle.checked : null;
  const lowDelayOn = lowDelay.value && driftOn !== false;
  useCastsKeepingSettings(driftOn === null ? null : lowDelayOn);
  let headStartNote: string | undefined;
  if (headStart?.envOverride === 0) headStartNote = t('settings.head_start_env_off');
  else if (headStart?.envOverride != null) {
    headStartNote = t('settings.head_start_env', { value: headStart.envOverride });
  } else if (canCastApps.value && lowDelayOn) headStartNote = t('settings.head_start_low_delay');

  return (
    <>
      <PageHeader title={t('nav.settings')} />

      <SettingsSection id="startup" title={t('settings.startup')}>
        <Switch
          label={t('settings.autostart')}
          description={t('settings.autostart_description')}
          checked={autostart ?? false}
          onChange={handleAutostartChange}
          disabled={autostart === null}
        />
      </SettingsSection>

      {/* Language Section: shown once there is a second language to pick */}
      {hasLanguageChoice(availableLanguages) && (
        <SettingsSection id="language" title={t('settings.language')}>
          <SettingsRow
            label={t('settings.display_language')}
            control={
              <Select
                label={t('settings.display_language')}
                hideLabel
                value={currentLanguage}
                options={availableLanguages.map((locale) => ({
                  value: locale,
                  label: LANGUAGE_NAMES[locale],
                }))}
                onChange={handleLanguageChange}
              />
            }
          />
        </SettingsSection>
      )}

      <SettingsSection id="appearance" title={t('settings.appearance')}>
        <SettingsRow
          label={t('settings.theme')}
          controlWidth="wide"
          help={currentTheme === 'auto' ? t('settings.theme_auto_desc') : undefined}
          control={(a11y) => (
            <SegmentedControl
              label={t('settings.theme')}
              hideLabel
              value={currentTheme}
              onChange={handleThemeChange}
              aria-describedby={a11y['aria-describedby']}
              options={[
                { value: 'auto', label: t('settings.theme_auto'), glyph: 'contrast' },
                { value: 'light', label: t('settings.theme_light'), glyph: 'sun' },
                { value: 'dark', label: t('settings.theme_dark'), glyph: 'moon' },
              ]}
            />
          )}
        />
      </SettingsSection>

      {canCastApps.value && (
        <SettingsSection
          id="casting"
          title={t('device.streaming')}
          description={t('settings.casting_description')}
        >
          <SettingsRow
            control={
              <Switch
                label={t('start_ceiling_enable')}
                description={t('start_ceiling_description')}
                checked={limit.on}
                onChange={(on) => setStartLimit({ ...limit, on })}
              />
            }
            detail={
              limit.on && (
                <Slider
                  label={t('start_ceiling_enable')}
                  value={limit.level}
                  onChange={(level) => setStartLimit({ ...limit, level })}
                  readout={3}
                />
              )
            }
          />

          <Switch
            label={t('low_delay_enable')}
            description={t('low_delay_description')}
            note={driftOn === false ? t('low_delay_needs_drift') : undefined}
            checked={lowDelayOn}
            onChange={setLowDelay}
            disabled={driftOn !== true}
          />
        </SettingsSection>
      )}

      <SettingsSection id="speakers" title={t('settings.speakers')}>
        <Switch
          label={t('settings.speaker_monitor')}
          description={t('settings.speaker_monitor_description')}
          note={monitorOverrideKey !== null ? t(monitorOverrideKey) : undefined}
          checked={speakerMonitor?.envOverride ?? speakerMonitor?.enabled ?? false}
          onChange={handleSpeakerMonitorChange}
          disabled={speakerMonitor === null || speakerMonitor.envOverride !== null}
        />

        <SettingsRow
          label={t('settings.head_start')}
          help={t('settings.head_start_description')}
          locked={headStart?.envOverride != null}
          note={headStartNote}
          detail={(a11y) => (
            <Slider
              id="settings-head-start"
              label={t('settings.head_start')}
              max={HEAD_START_MS_MAX}
              step={headStartStep}
              value={headStartMs ?? undefined}
              format={(ms) =>
                ms === 0 ? t('settings.head_start_off') : t('settings.head_start_ms', { value: ms })
              }
              readout={7}
              onChange={(ms) => setHeadStartState((setting) => setting && { ...setting, ms })}
              onCommit={handleHeadStartCommit}
              disabled={headStart === null || headStart.envOverride !== null}
              aria-describedby={a11y['aria-describedby']}
            />
          )}
        />

        <Switch
          label={t('settings.drift')}
          description={t('settings.drift_description')}
          note={driftToggle.hint ? t(driftToggle.hint.key) : undefined}
          checked={driftToggle.checked}
          onChange={handleDriftChange}
          disabled={driftToggle.disabled}
        />

        <Switch
          label={t('settings.diagnostics')}
          description={t('settings.diagnostics_description')}
          note={monitorOn === false ? t('settings.diagnostics_needs_monitor') : undefined}
          checked={showDiagnostics.value && monitorOn !== false}
          onChange={setShowDiagnostics}
          disabled={monitorOn !== true}
        />

        <AddressField
          kind="speaker"
          id="settings-speaker-ip"
          label={t('settings.add_speaker')}
          placeholder={t('onboarding.speakers.manual_ip_placeholder')}
          value={speakerIp}
          onChange={setSpeakerIp}
          onTest={handleAddSpeaker}
          action={{
            idle: t('onboarding.speakers.manual_add'),
            busy: t('onboarding.speakers.manual_testing'),
            failed: t('try_again'),
          }}
          list={manualIps}
          listLabel={t('settings.manual_speakers')}
          removeLabel={(address) => t('settings.remove_speaker_address', { address })}
          onRemove={handleRemoveSpeaker}
          removing={removingIp !== null}
        />
      </SettingsSection>

      <SettingsSection id="reset" title={t('settings.reset')}>
        <SettingsRow
          label={t('settings.reset_all')}
          help={t('settings.reset_all_description')}
          controlWidth="action"
          control={
            <Button
              kind="outline"
              disabled={!canReset}
              onClick={() => setConfirmReset(true)}
              aria-label={t('settings.reset_all')}
            >
              {t('settings.reset')}
            </Button>
          }
        />
      </SettingsSection>

      <SettingsSection id="about" title={t('settings.about')}>
        <DescriptionList
          kind="readout"
          rows={[
            {
              key: 'app',
              term: t('settings.about_app'),
              value: (
                <>
                  {appVersion ? t('settings.about_version', { version: appVersion }) : '—'}
                  <br />
                  {t('settings.about_protocol', { version: PROTOCOL_VERSION })}
                </>
              ),
            },
          ]}
        />
        <SettingsRow
          label={t('settings.updates')}
          help={t('settings.check_for_updates_description')}
          controlWidth="action"
          control={(a11y) => (
            <Button
              icon="external"
              onClick={handleCheckForUpdates}
              aria-describedby={a11y['aria-describedby']}
            >
              {t('settings.check_for_updates')}
            </Button>
          )}
        />
        <SettingsRow
          label={t('settings.introduction')}
          help={t('settings.introduction_description')}
          controlWidth="action"
          control={(a11y) => (
            <Button onClick={handleShowIntroduction} aria-describedby={a11y['aria-describedby']}>
              {t('settings.introduction_show')}
            </Button>
          )}
        />
        <SettingsRow
          label={t('privacy_policy')}
          help={t('privacy_policy_description')}
          controlWidth="action"
          control={(a11y) => (
            <Button
              icon="external"
              onClick={() => open(PRIVACY_URL)}
              aria-describedby={a11y['aria-describedby']}
            >
              {t('privacy_policy_read')}
            </Button>
          )}
        />
      </SettingsSection>

      <Dialog
        open={confirmReset}
        title={t('settings.reset_all')}
        description={t('settings.reset_all_description')}
        cancelLabel={t('cancel')}
        closeLabel={t('close')}
        confirm={{
          label: t('settings.reset'),
          failed: t('try_again'),
          onAction: handleReset,
        }}
        onClose={() => setConfirmReset(false)}
      />
    </>
  );
}
