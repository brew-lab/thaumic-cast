/**
 * The offscreen document's lifeline: a port it holds open to the service worker, so the
 * worker hears when the document goes away. The document holds the casts and the companion
 * connection, and its own goodbye messages (BROWSER_CAPTURE_ERROR, the companion's events)
 * cannot be sent once it has closed; the port's disconnect still arrives.
 */

/** The port's name, as the offscreen document connects and the worker listens. */
export const OFFSCREEN_LIFELINE_PORT = 'offscreen-lifeline';
