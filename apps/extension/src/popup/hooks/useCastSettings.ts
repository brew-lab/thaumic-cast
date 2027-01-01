import { useCallback, useEffect, useState } from 'preact/hooks';
import type { SupportedCodecsResult } from '@thaumic-cast/protocol';
import { loadCodecSupport } from '../../lib/codec-cache';
import {
  getDefaultExtensionSettings,
  loadExtensionSettings,
  parseStoredExtensionSettings,
  saveExtensionSettings,
  type ExtensionSettings,
} from '../../lib/settings';
import { noop } from '../../lib/noop';
import { useMountedRef } from './useMountedRef';
import { useStorageListener } from './useStorageListener';

/** What the popup's cast controls read. */
export interface CastSettings {
  /** The stored settings. */
  settings: ExtensionSettings;
  /** What this browser encodes; null while low delay, which it decides, is off. */
  codecSupport: SupportedCodecsResult | null;
  /** Chooses low delay for the next cast, or against it, and keeps the choice. */
  chooseLowDelay: (on: boolean) => void;
}

/**
 * The settings, kept up to date when the options page changes them.
 * @returns The settings, or null until they are read: what they decide is then in the popup's first
 *   frame
 */
export function useCastSettings(): CastSettings | null {
  const [read, setRead] = useState<Omit<CastSettings, 'chooseLowDelay'> | null>(null);
  const mountedRef = useMountedRef();

  /**
   * Takes the settings, with what the popup needs beside them.
   * @param settings - The settings
   */
  const take = async (settings: ExtensionSettings): Promise<void> => {
    const codecSupport = settings.lowDelay ? await loadCodecSupport().catch(() => null) : null;
    if (mountedRef.current) setRead({ settings, codecSupport });
  };

  useEffect(() => {
    loadExtensionSettings().catch(getDefaultExtensionSettings).then(take);
  }, []);

  useStorageListener<unknown>('extensionSettings', (stored) => {
    const parsed = parseStoredExtensionSettings(stored);
    if (parsed) void take(parsed);
  });

  const chooseLowDelay = useCallback((on: boolean): void => {
    setRead((prev) => prev && { ...prev, settings: { ...prev.settings, lowDelayChosen: on } });
    saveExtensionSettings({ lowDelayChosen: on }).catch(noop);
  }, []);

  return read && { ...read, chooseLowDelay };
}
