/**
 * Cross-cutting constants shared between the extension, desktop app, and server UIs.
 */

/**
 * The website's download page: the single destination for users who need the desktop
 * app, the server, the extension zip, or a newer version of any of them. Keep hardcoded
 * and literal so no remote resolution is ever required (PRIVACY.md relies on this).
 */
export const DOWNLOAD_URL = 'https://www.thaumiccast.com/download/';

/** The privacy policy on the website, which follows `PRIVACY.md`. */
export const PRIVACY_URL = 'https://www.thaumiccast.com/privacy/';

/**
 * Oldest wire-protocol semver a companion (desktop app or headless server) can
 * report without the extension suggesting an update. Below this, or with no
 * version reported, the popup shows a dismissible "update" prompt.
 *
 * Set to what v0.15.0 ships as a stopgap until the desktop app can update
 * itself: older companions still work, but nothing else tells their users that
 * a newer one exists.
 *
 * See `CONTRIBUTING.md` → Protocol versioning for when and how to bump this;
 * the policy lives there so it can't drift from this comment.
 */
export const MIN_COMPATIBLE_PROTOCOL_VERSION = '0.7.0';
