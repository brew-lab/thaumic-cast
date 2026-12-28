/**
 * Stand-in for the browser WebSocket during the handshake: the test opens it
 * and plays the server's part by hand.
 */
export class HandshakeSocket {
  /** Every socket opened since the test last emptied this, oldest first. */
  static instances: HandshakeSocket[] = [];
  static readonly CONNECTING = 0;
  static readonly OPEN = 1;
  static readonly CLOSING = 2;
  static readonly CLOSED = 3;

  binaryType = 'blob';
  readyState = HandshakeSocket.CONNECTING;
  bufferedAmount = 0;
  sent: string[] = [];
  onopen: (() => void) | null = null;
  onclose: ((event: CloseEvent) => void) | null = null;
  onerror: (() => void) | null = null;
  onmessage: ((event: MessageEvent) => void) | null = null;
  private listeners = new Set<(event: MessageEvent) => void>();

  /**
   * Opens a socket, which stays connecting until the test says otherwise.
   * @param url - The address
   */
  constructor(readonly url: string) {
    HandshakeSocket.instances.push(this);
  }

  /**
   * Adds a message listener.
   * @param _type - Always `message`
   * @param listener - What to call
   */
  addEventListener(_type: 'message', listener: (event: MessageEvent) => void): void {
    this.listeners.add(listener);
  }

  /**
   * Removes a message listener.
   * @param _type - Always `message`
   * @param listener - What was added
   */
  removeEventListener(_type: 'message', listener: (event: MessageEvent) => void): void {
    this.listeners.delete(listener);
  }

  /**
   * Records what was sent.
   * @param data - The text
   */
  send(data: string): void {
    this.sent.push(data);
  }

  /** Closes at once; the close event is the test's to send (`serverClose`). */
  close(): void {
    this.readyState = HandshakeSocket.CLOSED;
  }

  /** The connection opens. */
  open(): void {
    this.readyState = HandshakeSocket.OPEN;
    this.onopen?.();
  }

  /**
   * The server sends a text message.
   * @param message - The message, before it is made JSON
   */
  receive(message: unknown): void {
    const event = { data: JSON.stringify(message) } as MessageEvent;
    for (const listener of [...this.listeners]) listener(event);
    this.onmessage?.(event);
  }

  /**
   * The server closes the connection.
   * @param code - The close code
   * @param reason - Why, as the server says it
   */
  serverClose(code: number, reason = ''): void {
    this.readyState = HandshakeSocket.CLOSED;
    this.onclose?.({ code, reason } as CloseEvent);
  }
}
