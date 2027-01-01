import type { AudioCodec, VideoSyncReason } from '@thaumic-cast/protocol';
import type { ExtensionSettings } from './settings';

/**
 * Why a cast can never have video sync, whatever its page plays:
 * - `browser-capture`: it is a cast of the whole browser, which has no one page to lead.
 * - `pcm-only`: it is not PCM, the only format whose delay is known well enough.
 */
export type VideoSyncBlock = Extract<VideoSyncReason, 'browser-capture' | 'pcm-only'>;

/**
 * What keeps video sync from a cast, known before it starts. The running cast and Settings
 * both ask here.
 * @param captureMode - How the cast captures audio
 * @param codec - The codec a tab cast sends
 * @returns The reason, the capture mode first, or null when nothing does
 */
export function videoSyncBlock(
  captureMode: ExtensionSettings['captureMode'],
  codec: AudioCodec,
): VideoSyncBlock | null {
  if (captureMode !== 'tab') return 'browser-capture';
  return codec === 'pcm' ? null : 'pcm-only';
}
