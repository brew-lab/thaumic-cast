// The real-extension rig: launches Chromium with the built extension unpacked, opens the
// real toolbar popup with chrome.action.openPopup() and drives it over raw CDP (Playwright
// does not expose an action popup as a page). See README.md.
import { chromium } from '@playwright/test';
import { spawn } from 'node:child_process';
import { createHash } from 'node:crypto';
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import http from 'node:http';
import { deflateSync } from 'node:zlib';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const HERE = dirname(fileURLToPath(import.meta.url));
/** The app's English locale file, which every UI string the rig matches comes from. */
const LOCALE = join(HERE, '..', 'src', 'locales', 'en.json');

/** The built extension (`bun run build` in apps/extension). */
export const EXT = resolve(process.env.REALEXT_EXT ?? join(HERE, '..', 'dist'));
/** Where screenshots go. */
export const SHOTS = resolve(process.env.REALEXT_SHOTS ?? join(HERE, 'shots'));
/** Where the desktop app's download goes (DOWNLOAD_URL in @thaumic-cast/shared). */
export const DOWNLOAD_PAGE = 'https://www.thaumiccast.com/download/';
/** Where the privacy policy is (PRIVACY_URL in @thaumic-cast/shared). */
export const PRIVACY_PAGE = 'https://www.thaumiccast.com/privacy/';

/** The fake household's control API (real_ext_companion in thaumic-core). */
export const CONTROL = 'http://127.0.0.1:49499';
/** The port the page that plays a tone is served on. */
export const AUDIO_PORT = 8765;

/**
 * Waits.
 * @param {number} ms - How long
 * @returns {Promise<void>} Resolves after `ms`
 */
export function sleep(ms) {
  return new Promise((r) => setTimeout(r, ms));
}

/** Whether each check so far held. */
const results = [];

/**
 * Records one check.
 * @param {string} name - What was checked
 * @param {boolean} ok - Whether it held
 * @param {unknown} [detail] - What was seen, printed on failure
 */
export function check(name, ok, detail) {
  results.push(Boolean(ok));
  console.log(
    `${ok ? 'PASS' : 'FAIL'}  ${name}${ok ? '' : `\n      saw: ${JSON.stringify(detail)}`}`,
  );
}

/**
 * Says how many checks held, and ends the script: with 1 on any failure.
 * @param {string} pass - What the pass is called
 */
export function finish(pass) {
  const failed = results.filter((ok) => !ok).length;
  console.log(`\n${results.length - failed} passed, ${failed} failed (${pass}); shots in ${SHOTS}`);
  process.exit(failed ? 1 : 0);
}

/**
 * Polls until `probe` returns something truthy, or the time is up.
 * @param {() => Promise<unknown>} probe - What to ask
 * @param {number} [ms] - How long to wait
 * @returns {Promise<unknown>} The last answer
 */
export async function until(probe, ms = 6000) {
  const end = Date.now() + ms;
  let last;
  while (Date.now() < end) {
    last = await probe();
    if (last) return last;
    await sleep(250);
  }
  return last;
}

/**
 * The ID Chromium gives an unpacked extension: the SHA-256 of its absolute path, the first
 * 32 hex digits spelled a to p. Tab capture needs it allowlisted before launch.
 * @param {string} path - The extension's directory
 * @returns {string} The extension ID
 */
export function unpackedId(path) {
  const hex = createHash('sha256').update(path).digest('hex').slice(0, 32);
  return [...hex].map((c) => String.fromCharCode(97 + parseInt(c, 16))).join('');
}

/**
 * Calls the fake household's control API.
 * @param {string} path - For example `/volume?room=Office&v=20`
 * @returns {Promise<string>} The reply
 */
export async function control(path) {
  const read = /^\/(state|log|heard)\b/.test(path);
  const res = await fetch(CONTROL + path, { method: read ? 'GET' : 'POST' });
  return res.text();
}

/**
 * Starts the companion on the fake household.
 * @param {number} [port] - The port it takes; the first of the extension's range otherwise
 * @returns {Promise<import('node:child_process').ChildProcess>} Its process, once it listens
 */
export async function startCompanion(port = 49400) {
  const args = ['testing::real_ext_companion::real_ext_companion', '--ignored', '--nocapture'];
  const c = spawn(process.env.BIN, [...args, '--exact'], {
    stdio: ['ignore', 'pipe', 'pipe'],
    env: { ...process.env, REALEXT_PORT: String(port) },
  });
  let out = '';
  // It says it is ready on stderr.
  c.stdout.on('data', (d) => (out += d));
  c.stderr.on('data', (d) => (out += d));
  for (let i = 0; i < 80 && !out.includes('control on'); i++) await sleep(250);
  if (!out.includes('control on')) {
    c.kill('SIGKILL');
    throw new Error('the companion did not start: ' + out.slice(-400));
  }
  return c;
}

/**
 * Stops the companion the way a quit or a crash does: at once, without closing its sockets.
 * @param {import('node:child_process').ChildProcess} c - Its process
 * @returns {Promise<void>} Resolves once it has exited
 */
export async function stopCompanion(c) {
  if (c.exitCode !== null || c.signalCode !== null) return;
  c.kill('SIGKILL');
  await new Promise((r) => c.once('exit', r));
}

const TONE_PAGE = `<!doctype html><html><head><meta charset="utf-8"><title>Test tone</title></head>
<body><h1>Test tone</h1><button id="play">Play</button><audio id="a" loop></audio><script>
function wav(sec = 10, f = 330) {
  const sr = 44100, n = sr * sec, b = new ArrayBuffer(44 + n * 2), v = new DataView(b);
  const w = (o, s) => [...s].forEach((c, i) => v.setUint8(o + i, c.charCodeAt(0)));
  w(0, 'RIFF'); v.setUint32(4, 36 + n * 2, true); w(8, 'WAVEfmt '); v.setUint32(16, 16, true);
  v.setUint16(20, 1, true); v.setUint16(22, 1, true); v.setUint32(24, sr, true);
  v.setUint32(28, sr * 2, true); v.setUint16(32, 2, true); v.setUint16(34, 16, true);
  w(36, 'data'); v.setUint32(40, n * 2, true);
  for (let i = 0; i < n; i++) v.setInt16(44 + i * 2, Math.sin(2 * Math.PI * f * i / sr) * 3000, true);
  return URL.createObjectURL(new Blob([b], { type: 'audio/wav' }));
}
const a = document.getElementById('a'); a.src = wav();
document.getElementById('play').onclick = () => a.play(); a.play().catch(() => {});
const red = location.search === '?red';
navigator.mediaSession.metadata = new MediaMetadata({ title: red ? 'Titanium' : 'Test tone',
  artist: 'Real-extension rig',
  artwork: [{ src: location.origin + (red ? '/art-red.png' : '/art.png'), sizes: '96x96',
    type: 'image/png' }] });
</script></body></html>`;

/**
 * The tone's artwork, so an open tile draws its artwork-seeded band: a 96 px PNG, teal with a
 * gold disc by default (the popup decodes artwork with createImageBitmap, which takes no SVG).
 * @param {number[]} [ground] - The ground's RGB
 * @param {number[]} [disc] - The disc's RGB
 * @returns {Buffer} The PNG
 */
function artPng(ground = [0x2f, 0x7d, 0x6d], disc = [0xe8, 0xc5, 0x47]) {
  const size = 96;
  const rows = [];
  for (let y = 0; y < size; y++) {
    const row = [0];
    for (let x = 0; x < size; x++) {
      const inDisc = (x - 48) ** 2 + (y - 48) ** 2 < 28 ** 2;
      row.push(...(inDisc ? disc : ground));
    }
    rows.push(Buffer.from(row));
  }
  const crcTable = Array.from({ length: 256 }, (_, n) => {
    let c = n;
    for (let k = 0; k < 8; k++) c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
    return c >>> 0;
  });
  const crc = (buf) => {
    let c = 0xffffffff;
    for (const b of buf) c = crcTable[(c ^ b) & 0xff] ^ (c >>> 8);
    return (c ^ 0xffffffff) >>> 0;
  };
  const chunk = (type, data) => {
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length);
    const body = Buffer.concat([Buffer.from(type), data]);
    const sum = Buffer.alloc(4);
    sum.writeUInt32BE(crc(body));
    return Buffer.concat([len, body, sum]);
  };
  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(size, 0);
  ihdr.writeUInt32BE(size, 4);
  ihdr.set([8, 2, 0, 0, 0], 8);
  return Buffer.concat([
    Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]),
    chunk('IHDR', ihdr),
    chunk('IDAT', deflateSync(Buffer.concat(rows))),
    chunk('IEND', Buffer.alloc(0)),
  ]);
}
const ART = artPng();
/** A red artwork (`/?red`), whose seed sets the red guard on the open tile's band. */
const ART_RED = artPng([0xc8, 0x28, 0x1e], [0x96, 0x19, 0x14]);

/**
 * Serves a page that plays a tone, so a tab has audio to capture, and its artwork.
 * @returns {http.Server} The server, to close when done
 */
export function serveTone() {
  const server = http.createServer((req, res) => {
    if (req.url === '/art.png' || req.url === '/art-red.png') {
      res.setHeader('content-type', 'image/png');
      res.setHeader('access-control-allow-origin', '*');
      res.end(req.url === '/art.png' ? ART : ART_RED);
      return;
    }
    res.setHeader('content-type', 'text/html');
    res.end(TONE_PAGE);
  });
  server.listen(AUDIO_PORT, '127.0.0.1');
  return server;
}

/**
 * The source that reads a page on every frame, from the next one until {@link Target.recorded}
 * takes what it read. {@link Target.record} runs it in the page as it is; a page can also be
 * given it as it loads.
 * @param {string} body - The body of the function that reads it; what it returns is kept,
 *   unless that is undefined
 * @returns {string} The source
 */
export const everyFrame = (body) => `{
  const seen = (window.__seen = []);
  const read = () => { ${body} };
  const frame = () => {
    if (window.__seen !== seen) return;
    const now = read();
    if (now !== undefined) seen.push(now);
    requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}`;

/** A CDP session on one target, over its WebSocket. */
class Cdp {
  /**
   * Wraps an open socket.
   * @param {WebSocket} ws - The target's debugger socket
   */
  constructor(ws) {
    this.ws = ws;
    this.id = 0;
    this.pending = new Map();
    ws.addEventListener('message', (m) => {
      const msg = JSON.parse(m.data);
      if (!msg.id || !this.pending.has(msg.id)) return;
      const { res, rej } = this.pending.get(msg.id);
      this.pending.delete(msg.id);
      if (msg.error) rej(new Error(JSON.stringify(msg.error)));
      else res(msg.result);
    });
    // A target that has closed never answers.
    ws.addEventListener('close', () => {
      for (const { rej } of this.pending.values()) rej(new Error('the target closed'));
      this.pending.clear();
    });
  }

  /**
   * Connects to a target.
   * @param {string} url - Its webSocketDebuggerUrl
   * @returns {Promise<Cdp>} The session
   */
  static async connect(url) {
    const ws = new WebSocket(url);
    await new Promise((r, j) => {
      ws.addEventListener('open', r);
      ws.addEventListener('error', j);
    });
    return new Cdp(ws);
  }

  /**
   * Sends a CDP command.
   * @param {string} method - The command
   * @param {object} [params] - Its parameters
   * @returns {Promise<any>} Its result
   */
  send(method, params = {}) {
    const id = ++this.id;
    this.ws.send(JSON.stringify({ id, method, params }));
    return new Promise((res, rej) => this.pending.set(id, { res, rej }));
  }
}

/** An extension page (the popup, the options page) driven over CDP. */
export class Target {
  /**
   * Wraps a session.
   * @param {Cdp} cdp - The page's session
   */
  constructor(cdp) {
    this.cdp = cdp;
    /** Console errors, warnings and exceptions the page logged. */
    this.problems = [];
  }

  /**
   * Turns on the domains the rig uses and starts collecting console problems.
   * @returns {Promise<Target>} This target
   */
  async init() {
    await this.cdp.send('Runtime.enable');
    await this.cdp.send('Page.enable');
    this.cdp.ws.addEventListener('message', (m) => {
      const msg = JSON.parse(m.data);
      if (
        msg.method === 'Runtime.consoleAPICalled' &&
        ['error', 'assert'].includes(msg.params.type)
      ) {
        this.problems.push(msg.params.args.map((a) => a.value ?? a.description ?? '').join(' '));
      }
      if (msg.method === 'Runtime.exceptionThrown') {
        const d = msg.params.exceptionDetails;
        this.problems.push(d.exception?.description ?? d.text);
      }
    });
    return this;
  }

  /**
   * Runs the body of an async function in the page. Values reach it as `args`, a CDP call
   * argument, so none is ever spliced into the source.
   * @param {string} body - The function body; `return` gives the value back
   * @param {Record<string, unknown>} [args] - Values the body reads as `args.<name>`
   * @returns {Promise<any>} What it returned
   */
  async eval(body, args = {}) {
    const { result: global } = await this.cdp.send('Runtime.evaluate', {
      expression: 'globalThis',
    });
    const r = await this.cdp.send('Runtime.callFunctionOn', {
      functionDeclaration: `async function (args) { ${body} }`,
      objectId: global.objectId,
      arguments: [{ value: args }],
      awaitPromise: true,
      returnByValue: true,
      userGesture: true,
    });
    await this.cdp.send('Runtime.releaseObject', { objectId: global.objectId });
    if (r.exceptionDetails) {
      throw new Error(
        'eval: ' + (r.exceptionDetails.exception?.description ?? r.exceptionDetails.text),
      );
    }
    return r.result.value;
  }

  /**
   * Reads the page on every frame from here on, until {@link Target.recorded}.
   * @param {string} body - The function body that reads it; `return` keeps a value
   * @param {Record<string, unknown>} [args] - Values the body reads as `args.<name>`
   * @returns {Promise<void>} Resolves once recording
   */
  async record(body, args) {
    await this.eval(everyFrame(body), args);
  }

  /**
   * Ends the recording.
   * @returns {Promise<any[]>} What each frame read, in order
   */
  recorded() {
    return this.eval(`const seen = window.__seen; window.__seen = null; return seen`);
  }

  /**
   * Saves a screenshot to SHOTS.
   * @param {string} name - The file name, without .png
   * @returns {Promise<string>} The file's path
   */
  async shot(name) {
    const r = await this.cdp.send('Page.captureScreenshot', { format: 'png' });
    const file = join(SHOTS, `${name}.png`);
    writeFileSync(file, Buffer.from(r.data, 'base64'));
    return file;
  }

  /**
   * Emulates the colour scheme.
   * @param {boolean} dark - Dark, else light
   * @returns {Promise<void>} Resolves once set
   */
  async scheme(dark) {
    await this.cdp.send('Emulation.setEmulatedMedia', {
      features: [{ name: 'prefers-color-scheme', value: dark ? 'dark' : 'light' }],
    });
  }

  /**
   * Sends one mouse event.
   * @param {string} type - mouseMoved, mousePressed or mouseReleased
   * @param {number} x - CSS pixels from the viewport's start
   * @param {number} y - CSS pixels from the viewport's top
   * @param {number} [clicks] - Which click it is: 2 for the second of a double-click
   * @returns {Promise<void>} Resolves once sent
   */
  async mouse(type, x, y, clicks = 1) {
    await this.cdp.send('Input.dispatchMouseEvent', {
      type,
      x,
      y,
      button: 'left',
      clickCount: type === 'mouseMoved' ? 0 : clicks,
    });
  }

  /**
   * Clicks a point the way a user does.
   * @param {{x: number, y: number}} at - The point
   * @param {number} [clicks] - Which click it is: 2 for the second of a double-click
   * @returns {Promise<void>} Resolves a moment after the click
   */
  async clickAt({ x, y }, clicks = 1) {
    await this.mouse('mouseMoved', x, y);
    await this.mouse('mousePressed', x, y, clicks);
    // The click may close its own page before it is answered: a link in the popup opens a tab.
    await this.mouse('mouseReleased', x, y, clicks).catch((e) => {
      if (this.cdp.ws.readyState === WebSocket.OPEN) throw e;
    });
    await sleep(250);
  }

  /**
   * Clicks the first element matching `selector` whose text or label includes `text`.
   * @param {string} selector - A CSS selector
   * @param {string} [text] - Text it must include
   * @param {number} [clicks] - Which click it is: 2 for the second of a double-click
   * @returns {Promise<void>} Resolves a moment after the click
   */
  async click(selector, text = '', clicks = 1) {
    const at = await this.eval(
      `
      const e = [...document.querySelectorAll(args.selector)].find((e) =>
        (e.innerText || e.getAttribute('aria-label') || '').includes(args.text));
      if (!e) return null;
      // Instant: the page scrolls smoothly, and a box read mid-scroll misses the element.
      e.scrollIntoView({ block: 'nearest', behavior: 'instant' });
      const r = e.getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`,
      { selector, text },
    );
    if (!at) throw new Error(`click: no ${selector} with "${text}"`);
    await this.clickAt(at, clicks);
  }

  /**
   * Clicks the room row whose name is exactly `name`.
   * @param {string} name - The room
   * @returns {Promise<void>} Resolves a moment after the click
   */
  async clickRoom(name) {
    const at = await this.eval(
      `
      const l = [...document.querySelectorAll('label')].find((l) =>
        l.innerText.split('\\n')[0].trim() === args.name);
      if (!l) return null;
      l.scrollIntoView({ block: 'nearest', behavior: 'instant' });
      const r = l.getBoundingClientRect();
      return { x: r.x + 24, y: r.y + r.height / 2 };`,
      { name },
    );
    if (!at) throw new Error(`no room ${name}`);
    await this.clickAt(at);
  }

  /**
   * Asks for this tab's rooms: while another tab casts they wait behind "Cast this tab".
   * @returns {Promise<void>} Resolves once they show
   */
  async castThisTab() {
    await this.click('[data-sticky-bar] button', t('cast_this_tab'));
    for (let i = 0; i < 40; i++) {
      if (await this.eval(`return Boolean(document.querySelector('label input[type=checkbox]'))`))
        return;
      await sleep(50);
    }
    throw new Error('castThisTab: the rooms did not show');
  }

  /**
   * Presses a key.
   * @param {string} key - The key, for example Enter
   * @returns {Promise<void>} Resolves once sent
   */
  async key(key) {
    // The virtual key code (and Enter's text) is what makes Chromium act on the key: submit a
    // form, delete, move focus. Without it the event reaches only key listeners.
    const codes = { Enter: 13, Backspace: 8, Tab: 9, Escape: 27, ' ': 32, Delete: 46 };
    const vk = codes[key];
    const extra = vk ? { windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk } : {};
    const code = key === ' ' ? 'Space' : key;
    await this.cdp.send('Input.dispatchKeyEvent', {
      type: key === 'Enter' ? 'keyDown' : 'rawKeyDown',
      key,
      code,
      ...(key === 'Enter' ? { text: '\r' } : {}),
      ...extra,
    });
    await this.cdp.send('Input.dispatchKeyEvent', { type: 'keyUp', key, code, ...extra });
  }

  /**
   * Types text into the focused field.
   * @param {string} text - The text
   * @returns {Promise<void>} Resolves once typed
   */
  async type(text) {
    await this.cdp.send('Input.insertText', { text });
  }

  /**
   * Every range input, as `label=value`, `(disabled)` when disabled.
   * @returns {Promise<string[]>} One entry per slider
   */
  ranges() {
    return this.eval(`return [...document.querySelectorAll('input[type=range]')].map((r) =>
      r.getAttribute('aria-label') + '=' + r.value + (r.disabled ? '(disabled)' : ''));`);
  }

  /**
   * The page's visible text.
   * @returns {Promise<string>} document.body.innerText
   */
  text() {
    return this.eval('return document.body.innerText');
  }

  /** Closes the session. */
  close() {
    this.cdp.ws.close();
  }
}

/**
 * Launches Chromium with the extension and returns handles to drive it.
 * @param {object} [options] - Launch options
 * @param {string} [options.profile] - Profile name; its directory is under the temp dir
 * @param {number} [options.scale] - Device scale factor (1.25 for 125 %)
 * @param {boolean} [options.dark] - Start the browser itself dark
 * @param {boolean} [options.fresh] - Start from an empty profile
 * @param {string[]} [options.also] - More unpacked extensions to load beside it (another copy of
 *   the extension, as a store install beside an unpacked build gives); the helpers drive EXT
 * @returns {Promise<object>} The browser, its context, the service worker and helpers
 */
export async function launch({
  profile = 'check',
  scale = 1,
  dark = false,
  fresh = true,
  also = [],
} = {}) {
  const dir = join(tmpdir(), `thaumic-real-ext-${profile}`);
  if (fresh) rmSync(dir, { recursive: true, force: true });
  mkdirSync(SHOTS, { recursive: true });
  const port = 9333 + Math.floor(Math.random() * 500);
  const cp = spawn(
    process.env.CHROME ?? chromium.executablePath(),
    [
      `--user-data-dir=${dir}`,
      `--remote-debugging-port=${port}`,
      '--no-first-run',
      '--no-default-browser-check',
      '--autoplay-policy=no-user-gesture-required',
      `--force-device-scale-factor=${scale}`,
      // The browser's own scheme: a page reports it as it loads, before any emulation.
      ...(dark ? ['--force-dark-mode'] : []),
      `--disable-extensions-except=${[EXT, ...also].join(',')}`,
      `--load-extension=${[EXT, ...also].join(',')}`,
      `--allowlisted-extension-id=${unpackedId(EXT)}`,
      '--auto-accept-this-tab-capture',
      // Nothing is played on this computer: a tab's sound goes nowhere but into the cast.
      '--disable-audio-output',
      // Lets CDP's Extensions.loadUnpacked reload the extension in place, as an update does.
      '--enable-unsafe-extension-debugging',
      '--window-size=1200,900',
      'about:blank',
    ],
    // Chromium would connect to the sound server even so, if it found one.
    { stdio: 'ignore', env: { ...process.env, PULSE_SERVER: 'unix:/nonexistent' } },
  );
  let browser;
  for (let i = 0; i < 40 && !browser; i++) {
    await sleep(250);
    browser = await chromium.connectOverCDP(`http://127.0.0.1:${port}`).catch(() => undefined);
  }
  if (!browser) throw new Error('Chromium did not start');
  const ctx = browser.contexts()[0];
  let sw;
  for (let i = 0; i < 40 && !sw; i++) {
    sw = ctx
      .serviceWorkers()
      .find((w) =>
        w.url().startsWith(`chrome-extension://${unpackedId(EXT)}/service-worker-loader`),
      );
    if (!sw) await sleep(250);
  }
  if (!sw) throw new Error('the extension did not load from ' + EXT);
  const id = sw.url().split('/')[2];
  const targets = async () => (await fetch(`http://127.0.0.1:${port}/json`)).json();

  const env = { browser, ctx, sw, id, port, targets };
  /** New tabs since {@link env.watchNewTabs}, each with the first address it was given. */
  let newTabs = [];
  let tabEvents;
  /**
   * Starts recording the address each new tab is opened with, from the browser's target events.
   * That is the address a link or `chrome.tabs.create` named, whether or not the network can
   * load it: Playwright's page URL becomes `chrome-error://chromewebdata/` when it cannot, and
   * the extension, without the tabs permission, sees no address at all.
   * @returns {Promise<void>} Resolves once recording, with nothing recorded yet
   */
  env.watchNewTabs = async () => {
    newTabs = [];
    if (tabEvents) return;
    tabEvents = await browser.newBrowserCDPSession();
    // A link's tab is made blank and then given its address; a created one has it at once.
    // Only a tab created since the watch began counts; a change only fills in its address.
    tabEvents.on('Target.targetCreated', ({ targetInfo: t }) => {
      if (t.type === 'page' && !t.url.startsWith('chrome-extension://')) {
        newTabs.push({ targetId: t.targetId, url: t.url });
      }
    });
    tabEvents.on('Target.targetInfoChanged', ({ targetInfo: t }) => {
      const known = newTabs.find((x) => x.targetId === t.targetId);
      if (known && (!known.url || known.url === 'about:blank')) known.url = t.url;
    });
    await tabEvents.send('Target.setDiscoverTargets', { discover: true });
    newTabs = [];
  };
  /**
   * Waits for a tab opened since {@link env.watchNewTabs}, then closes it.
   * @returns {Promise<string|undefined>} The address it was opened with, or undefined when none
   */
  env.newTab = async () => {
    const addressed = () => newTabs.find((t) => t.url && t.url !== 'about:blank');
    for (let i = 0; i < 25 && !addressed(); i++) await sleep(200);
    const tab = addressed() ?? newTabs[0];
    if (tab) await tabEvents.send('Target.closeTarget', { targetId: tab.targetId }).catch(() => {});
    return tab?.url;
  };
  /**
   * Opens the tone page in a tab and plays it.
   * @param {object} [page] - A Playwright page to reuse; a new tab otherwise
   * @param {string} [query] - `?red` for "Titanium" with a red artwork
   * @returns {Promise<object>} The page
   */
  env.audioTab = async (page, query = '') => {
    const p = page ?? (ctx.pages().find((x) => x.url() === 'about:blank') || (await ctx.newPage()));
    await p.goto(`http://127.0.0.1:${AUDIO_PORT}/${query}`);
    await p.bringToFront();
    await p.click('#play').catch(() => {});
    return p;
  };
  /**
   * Attaches to the first page target whose URL includes `part`.
   * @param {string} part - Part of its URL
   * @returns {Promise<Target>} The target
   */
  env.attach = async (part) => {
    for (let i = 0; i < 30; i++) {
      const t = (await targets()).find((x) => x.type === 'page' && x.url.includes(part));
      if (t) return new Target(await Cdp.connect(t.webSocketDebuggerUrl)).init();
      await sleep(200);
    }
    throw new Error('no target ' + part);
  };
  /**
   * Attaches to the offscreen document, which reports the browser's theme to the background.
   * @returns {Promise<Target>} The offscreen document
   */
  env.offscreen = async () => {
    for (let i = 0; i < 30; i++) {
      const t = (await targets()).find((x) => x.url.includes('/src/offscreen/offscreen.html'));
      if (t) return new Target(await Cdp.connect(t.webSocketDebuggerUrl)).init();
      await sleep(200);
    }
    throw new Error('no offscreen document');
  };
  /**
   * Opens the real toolbar popup over the active tab and attaches to it.
   * @param {object} [opts] - Options
   * @param {boolean} [opts.dark] - Colour scheme to emulate
   * @param {number} [opts.settle] - How long to wait for it to render, in ms
   * @returns {Promise<Target>} The popup
   */
  env.popup = async ({ dark, settle = 1200 } = {}) => {
    for (const t of (await targets()).filter((x) => x.url.includes('/src/popup/index.html'))) {
      await fetch(`http://127.0.0.1:${port}/json/close/${t.id}`).catch(() => {});
    }
    await sleep(400);
    let result;
    for (let i = 0; i < 5 && result !== 'ok'; i++) {
      result = await sw.evaluate(() =>
        chrome.action.openPopup().then(
          () => 'ok',
          (e) => e.message,
        ),
      );
      if (result !== 'ok') {
        await ctx
          .pages()
          .filter((x) => x.url().startsWith('http'))
          .at(-1)
          ?.bringToFront();
        await sleep(500);
      }
    }
    if (result !== 'ok') throw new Error('openPopup: ' + result);
    const popup = await env.attach('/src/popup/index.html');
    if (dark !== undefined) await popup.scheme(dark);
    await sleep(settle);
    return popup;
  };
  /**
   * Opens the options page in a tab and attaches to it.
   * @returns {Promise<Target>} The options page
   */
  env.options = async () => {
    const page = await ctx.newPage();
    await page.goto(`chrome-extension://${id}/src/options/index.html`);
    await sleep(800);
    return env.attach('/src/options/index.html');
  };
  /**
   * Lets the extension onto every site, as "Allow" in the prompt Video sync brings up does. No
   * script can press that, so it is granted from the browser's own extensions page.
   * @returns {Promise<void>} Resolves once granted
   */
  env.allowAllSites = async () => {
    const page = await ctx.newPage();
    await page.goto('chrome://extensions');
    await page.evaluate(async (ext) => {
      for (const host of ['http://*/*', 'https://*/*']) {
        await chrome.developerPrivate.addHostPermission(ext, host);
      }
    }, id);
    await page.close();
  };
  /**
   * Closes the browser.
   * @returns {Promise<void>} Resolves once closed
   */
  env.close = async () => {
    await browser.close().catch(() => {});
    cp.kill();
  };
  return env;
}

/**
 * Layout facts of a page that review checks lean on: the root, the page scrollers, header and
 * main boxes, and the colour painted in the root's gutters.
 */
export const METRICS = `
const box = (e) => {
  if (!e) return null;
  const r = e.getBoundingClientRect();
  const cs = getComputedStyle(e);
  return { x: r.x, y: r.y, w: r.width, h: r.height, right: r.right, cw: e.clientWidth,
    sw: e.scrollWidth, ch: e.clientHeight, sh: e.scrollHeight, gutter: cs.scrollbarGutter,
    bg: cs.backgroundColor, overflowY: cs.overflowY };
};
return {
  vw: innerWidth, vh: innerHeight,
  html: box(document.documentElement),
  scrollers: [...document.querySelectorAll('[data-scroller]')].map(box),
  header: box(document.querySelector('header')),
  main: box(document.querySelector('main')),
};`;

// ─── Strings ────────────────────────────────────────────────────────────────

/** The app's English strings, flattened to dotted keys (`onboarding.next`). */
const STRINGS = (() => {
  const flat = {};
  const walk = (node, prefix) => {
    for (const [k, v] of Object.entries(node)) {
      const key = prefix ? `${prefix}.${k}` : k;
      if (typeof v === 'string') flat[key] = v;
      else walk(v, key);
    }
  };
  walk(JSON.parse(readFileSync(LOCALE, 'utf8')), '');
  return flat;
})();

/**
 * The raw string for a locale key, so the rig follows the copy instead of quoting it.
 * @param {string} key - A dotted locale key
 * @returns {string} The string, with its {{values}} unfilled
 * @throws {Error} If the key does not exist
 */
function raw(key) {
  const s = STRINGS[key];
  if (s === undefined) throw new Error(`no locale string "${key}"`);
  return s;
}

/**
 * A locale string as the app shows it, with its {{values}} filled in. A `count` value picks
 * the `_one` or `_other` form, as i18next does in English.
 * @param {string} key - A dotted locale key, without a plural suffix
 * @param {Record<string, string | number>} [values] - The values to fill in
 * @returns {string} The text the app shows
 */
export function t(key, values = {}) {
  const plural =
    typeof values.count === 'number' ? `${key}_${values.count === 1 ? 'one' : 'other'}` : key;
  const s = raw(plural in STRINGS ? plural : key);
  return s.replace(/\{\{(\w+)\}\}/g, (_, name) => {
    if (!(name in values)) throw new Error(`locale string "${key}" needs {{${name}}}`);
    return String(values[name]);
  });
}

/**
 * The fixed text before a locale string's first {{value}}, for matching a string whose
 * values the rig does not know (`Stop casting` from `Stop casting {{title}}`).
 * @param {string} key - A dotted locale key
 * @returns {string} The text before the first value, trimmed
 */
export function lead(key) {
  return raw(key).split('{{')[0].trim();
}

/**
 * The longest fixed run of a locale string between its {{values}}, for matching it
 * anywhere in a page's text without knowing the values.
 * @param {string} key - A dotted locale key
 * @returns {string} The longest run, trimmed
 */
export function part(key) {
  return raw(key)
    .split(/\{\{\w+\}\}/)
    .map((s) => s.trim())
    .reduce((a, b) => (b.length > a.length ? b : a), '');
}
