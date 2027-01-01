/**
 * Codec Support Cache Module
 *
 * Centralizes codec detection result caching to prevent duplication
 * and ensure consistency across background, options, and offscreen contexts.
 *
 * Note: Actual codec detection (detectSupportedCodecs) must be called from
 * a window context (popup, options page or offscreen document) since
 * AudioEncoder is not available in service workers.
 */

import { detectSupportedCodecs, type SupportedCodecsResult } from '@thaumic-cast/protocol';
import { noop } from './noop';

/** Storage key for caching codec detection results in session storage. */
const CODEC_CACHE_KEY = 'codecSupportCache';

/**
 * Retrieves cached codec support from session storage.
 * @returns The cached codec support, or null if not cached
 */
export async function getCachedCodecSupport(): Promise<SupportedCodecsResult | null> {
  const cached = await chrome.storage.session.get(CODEC_CACHE_KEY);
  return (cached[CODEC_CACHE_KEY] as SupportedCodecsResult) ?? null;
}

/**
 * Caches codec support in session storage.
 * @param result - The codec support result to cache
 */
export async function setCachedCodecSupport(result: SupportedCodecsResult): Promise<void> {
  await chrome.storage.session.set({ [CODEC_CACHE_KEY]: result });
}

/**
 * Reads codec support, detecting it the first time it is asked for in a browser
 * session. Only for a window context.
 * @returns The codec support
 */
export async function loadCodecSupport(): Promise<SupportedCodecsResult> {
  const cached = await getCachedCodecSupport();
  if (cached) return cached;
  const result = await detectSupportedCodecs();
  // Not waited for: it only saves the next one the detection.
  void setCachedCodecSupport(result).catch(noop);
  return result;
}
