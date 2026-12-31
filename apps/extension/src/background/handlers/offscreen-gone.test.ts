import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { createEncoderConfig } from '@thaumic-cast/protocol';
import type { BackgroundToPopupMessage } from '../../lib/messages';
import { resetChromeStub } from '../../test-support/chrome-stub';
import { getAwayEvents } from '../away-log';
import { notificationService } from '../notification-service';
import { clearAllSessions, getSessionCount, registerSession } from '../session-manager';
import { handleOffscreenGone } from './connection';

const ENCODER = createEncoderConfig({ codec: 'pcm' });

interface RuntimeWithContexts {
  ContextType?: { OFFSCREEN_DOCUMENT: string };
  getContexts?: () => Promise<unknown[]>;
}
const runtime = chrome.runtime as unknown as RuntimeWithContexts;
let documents: unknown[] = [];

const notifications: BackgroundToPopupMessage[] = [];
let unsubscribe = (): void => {};

beforeEach(() => {
  resetChromeStub();
  clearAllSessions();
  runtime.ContextType = { OFFSCREEN_DOCUMENT: 'OFFSCREEN_DOCUMENT' };
  runtime.getContexts = async () => documents;
  registerSession(1, 'stream-1', ['10.0.0.1'], ['Kitchen'], ENCODER, false, 'tab', false);
  registerSession(2, 'stream-2', ['10.0.0.2'], ['Office'], ENCODER, false, 'tab', false);
  notifications.length = 0;
  unsubscribe = notificationService.subscribe((msg) => notifications.push(msg));
});

afterEach(() => {
  unsubscribe();
  clearAllSessions();
  delete runtime.getContexts;
  delete runtime.ContextType;
});

describe('handleOffscreenGone', () => {
  it('should end every cast and report the connection lost when the document has gone', async () => {
    documents = [];
    await handleOffscreenGone();

    expect(getSessionCount()).toBe(0);
    expect(notifications).toContainEqual({ type: 'WS_CONNECTION_LOST', reason: 'reconnecting' });
  });

  it('should announce each ended cast to the popup and the away log', async () => {
    documents = [];
    await handleOffscreenGone();

    const why = { type: 'CAST_AUTO_STOPPED', reason: 'offscreen_gone' } as const;
    const stopped = notifications.filter((msg) => msg.type === why.type);
    expect(stopped).toEqual([
      { ...why, tabId: 1, speakerIp: '10.0.0.1', rooms: ['Kitchen'], name: 'Kitchen' },
      { ...why, tabId: 2, speakerIp: '10.0.0.2', rooms: ['Office'], name: 'Office' },
    ]);
    const away = await getAwayEvents();
    expect(away.filter((event) => event.key === 'auto_stop_offscreen_gone')).toHaveLength(2);
  });

  it('should change nothing when the port dropped but the document is still there', async () => {
    documents = [{ contextType: 'OFFSCREEN_DOCUMENT' }];
    await handleOffscreenGone();

    expect(getSessionCount()).toBe(2);
    expect(notifications).not.toContainEqual(
      expect.objectContaining({ type: 'WS_CONNECTION_LOST' }),
    );
    expect(notifications).not.toContainEqual(
      expect.objectContaining({ type: 'CAST_AUTO_STOPPED' }),
    );
  });
});
