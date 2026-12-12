import { afterEach, beforeEach, describe, expect, it } from 'bun:test';
import { createEncoderConfig } from '@thaumic-cast/protocol';
import type { BackgroundToPopupMessage } from '../../lib/messages';
import { resetChromeStub } from '../../test-support/chrome-stub';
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

  it('should change nothing when the port dropped but the document is still there', async () => {
    documents = [{ contextType: 'OFFSCREEN_DOCUMENT' }];
    await handleOffscreenGone();

    expect(getSessionCount()).toBe(2);
    expect(notifications).not.toContainEqual(
      expect.objectContaining({ type: 'WS_CONNECTION_LOST' }),
    );
  });
});
