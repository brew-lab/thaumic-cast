// The options page pass of the real-extension check: the built options page, against the real
// companion, at a wide, a medium and a narrow window. It checks the page's layout as shipped:
// one content column and one scroller, the sections in the drawing's order, a rule between
// items and none under a heading or round a Notice, every row's control on one edge per
// section, Theme's control on its line from a 25rem card, Quality two by two from Economical,
// Start no louder than first in Finer points, the readouts (Audio's and About's) ruled with
// every value on the end edge, Bespoke with Advanced open (rules inside, controls and the
// readout's values on the card's end edge, every row's help on one edge, the wide row's too),
// nothing moving when a setting saves, Low delay's Switch and what Audio then says, the Toast's
// bar sticky with the focused control never under it, a Notice in a section keeping its own
// padding, Reset all settings (asks first,
// Cancel changes nothing, Reset puts the defaults back and keeps the companion's address),
// About's Check for updates (the download page unpacked, each answer of a stand-in store),
// About's Show again (the popup opened on the onboarding's first step, or the toolbar note), and
// #about landing on About. Run
// from check.mjs; the run's scale and scheme come from it.
import { writeFileSync } from 'node:fs';
import { join } from 'node:path';
import * as lib from './lib.mjs';

/** The sections, in the drawing's order (Language is hidden while there is one language). */
const ORDER = [
  lib.t('appearance_section_title'),
  lib.t('server_section_title'),
  lib.t('audio_section_title'),
  lib.t('advanced_section_title'),
  lib.t('sets_section_title'),
  lib.t('reset'),
  lib.t('about_section_title'),
];

/** The Reset all settings button, by its label. */
const RESET_ALL = `button[aria-label="${lib.t('reset_all')}"]`;

/** The windows the page is checked at, in CSS px. */
const WIDTHS = [1200, 600, 400];

/**
 * Everything the layout checks read, in one pass over the page.
 * @param {import('./lib.mjs').Target} o - The options page
 * @returns {Promise<object>} The facts
 */
const layout = (o) =>
  o.eval(`
    const px = (v) => parseFloat(v) || 0;
    const main = document.querySelector('main');
    const sections = [...main.querySelectorAll(':scope > section')];
    const scrollers = [...document.querySelectorAll('body *')].filter((e) => {
      const y = getComputedStyle(e).overflowY;
      return (y === 'auto' || y === 'scroll') && e.scrollHeight > e.clientHeight + 1;
    }).map((e) => e.tagName + '.' + e.className);
    const per = sections.map((s) => {
      const r = s.getBoundingClientRect();
      const cs = getComputedStyle(s);
      const edge = r.right - px(cs.paddingInlineEnd) - px(cs.borderInlineEndWidth);
      const grid = s.querySelector('[data-settings-grid="section"]');
      const head = grid.previousElementSibling;
      const items = [...grid.children].map((c) => ({
        what: c.hasAttribute('data-notice') ? 'notice' : c.tagName.toLowerCase(),
        rule: px(getComputedStyle(c).borderBlockStartWidth),
      }));
      // Every narrow row's control (a Switch's track, a Select) and where it ends.
      const ends = [...grid.querySelectorAll(':scope > [data-setrow]')]
        .filter((row) => row.getAttribute('data-width') !== 'wide')
        .map((row) => row.querySelector('button[role="switch"], select'))
        .filter(Boolean)
        .map((c) => Math.round(c.getBoundingClientRect().right * 10) / 10);
      // Each wide row: where its name and its control (a SegmentedControl, a Select) sit.
      const wide = [...grid.querySelectorAll(':scope > [data-setrow][data-width="wide"]')]
        .map((row) => {
          const l = row.querySelector('p')?.getBoundingClientRect();
          const c = row.querySelector('[role="radiogroup"], select')?.getBoundingClientRect();
          return l && c ? {
            name: row.querySelector('p').innerText.trim(),
            right: Math.round(c.right * 10) / 10,
            oneLine: c.top < l.bottom && c.bottom > l.top,
          } : null;
        }).filter(Boolean);
      return {
        title: s.querySelector('h2')?.innerText.trim(),
        wide,
        left: Math.round(r.left), right: Math.round(r.right), edge: Math.round(edge * 10) / 10,
        headRule: px(getComputedStyle(head).borderBlockEndWidth),
        tracks: getComputedStyle(grid).display === 'grid'
          ? getComputedStyle(grid).gridTemplateColumns.split(' ').length : 0,
        items, ends,
        first: grid.firstElementChild?.innerText.split('\\n')[0].trim(),
        radios: [...s.querySelectorAll('fieldset input[type=radio]')]
          .map((i) => Math.round(i.getBoundingClientRect().left)),
        choices: [...s.querySelectorAll('fieldset input[type=radio]')]
          .map((i) => i.closest('label')?.innerText.split('\\n')[0].split(' (')[0].trim()),
      };
    });
    return {
      vw: innerWidth,
      column: Math.round(main.getBoundingClientRect().width),
      overflow: document.documentElement.scrollWidth - document.documentElement.clientWidth,
      scrollers, sections: per,
    };`);

/**
 * The items of a section whose rule is wrong: one after the first takes a rule, except a
 * Notice, the item after a Notice or a subheading, and help (a paragraph).
 * @param {{what: string, rule: number}[]} items - The section's items
 * @returns {object[]} The wrong ones
 */
function wrongRules(items) {
  return items
    .map((item, i) => {
      const prev = items[i - 1];
      const plain =
        i === 0 ||
        item.what === 'notice' ||
        item.what === 'p' ||
        prev.what === 'notice' ||
        prev.what === 'h3';
      return { i, ...item, ok: plain ? item.rule === 0 : item.rule > 0 };
    })
    .filter((r) => !r.ok);
}

/**
 * The readouts (M-dl) in a section: per row, whether it is ruled, where its value ends against
 * the card's end edge, and whether term and value share a line and could.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {string} title - The section's name
 * @returns {Promise<object>} The facts
 */
const readouts = (o, title) =>
  o.eval(
    `
    const px = (v) => parseFloat(v) || 0;
    const s = [...document.querySelectorAll('main > section')]
      .find((x) => x.querySelector('h2').innerText === args.title);
    const r = s.getBoundingClientRect(), cs = getComputedStyle(s);
    const edge = r.right - px(cs.paddingInlineEnd) - px(cs.borderInlineEndWidth);
    return [...s.querySelectorAll('dl')].map((dl) => {
      const box = dl.getBoundingClientRect();
      return {
        overflow: dl.scrollWidth - dl.clientWidth,
        rows: [...dl.querySelectorAll(':scope > div')].map((pair, i) => {
          const dt = pair.querySelector('dt'), dd = pair.querySelector('dd');
          const t = dt.getBoundingClientRect(), v = dd.getBoundingClientRect();
          const probe = dd.cloneNode(true);
          probe.style.cssText = 'position:absolute;inline-size:max-content;white-space:nowrap';
          pair.append(probe);
          const natural = probe.getBoundingClientRect().width;
          probe.remove();
          const gap = px(getComputedStyle(pair).columnGap);
          // Not a width in CSS px: a hairline snaps to a device pixel (0.8px at 125 %).
          const rule = px(getComputedStyle(pair).borderBlockStartWidth);
          return {
            term: dt.innerText,
            ruled: i === 0 ? rule === 0 : rule > 0,
            end: Math.round(Math.abs(v.right - edge) * 10) / 10,
            inside: v.left >= box.left - 0.5,
            oneLine: v.top < t.bottom - 1,
            fits: t.width + gap + natural <= box.width + 0.5,
          };
        }),
      };
    });`,
    { title },
  );

/**
 * The readout rows that break M-dl: not ruled, off the card's end edge, out of the list, or
 * wrapped though they fit (or on one line though they do not).
 * @param {object[]} lists - What readouts() read
 * @returns {object[]} The wrong rows, with the list's overflow
 */
const wrongReadout = (lists) =>
  lists.flatMap((l) =>
    l.rows
      .filter((row) => !row.ruled || row.end > 1 || !row.inside || row.oneLine !== row.fits)
      .concat(l.overflow > 0 ? [{ overflow: l.overflow }] : []),
  );

/**
 * Sets the window's CSS width (the run's scale stays the device scale).
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {number} width - CSS px
 * @param {number} scale - The device scale
 * @param {number} [height] - CSS px
 */
export async function resize(o, width, scale, height = 900) {
  await o.cdp.send('Emulation.setDeviceMetricsOverride', {
    width,
    height,
    deviceScaleFactor: scale,
    mobile: false,
  });
  await lib.sleep(700);
}

/**
 * Brings the Switch of the row named `name` into view.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {string} name - The row's name
 * @param {ScrollLogicalPosition} [block] - Where in the window
 * @returns {Promise<{x: number, y: number}>} Its centre, to click
 */
const showSwitch = (o, name, block = 'center') =>
  o.eval(
    `
    const sw = [...document.querySelectorAll('button[role=switch]')]
      .find((b) => b.closest('[data-setrow]').innerText.trim().startsWith(args.name));
    sw.scrollIntoView({ block: args.block, behavior: 'instant' });
    const r = sw.getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`,
    { name, block },
  );

/**
 * Clicks the Switch of the row named `name`, the way a user does.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {string} name - The row's name
 * @param {ScrollLogicalPosition} [block] - Where in the window it is pressed
 */
export async function clickSwitch(o, name, block) {
  await o.clickAt(await showSwitch(o, name, block));
}

/**
 * Changes stored settings, which the page then takes over.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {object} settings - The ones to change
 * @returns {Promise<void>} Resolves once they are stored
 */
export const store = (o, settings) =>
  o.eval(
    `const s = (await chrome.storage.local.get('extensionSettings')).extensionSettings;
    await chrome.storage.local.set({ extensionSettings: { ...s, ...args } });`,
    settings,
  );

/** Where Check for updates sends an unpacked copy (DOWNLOAD_URL in @thaumic-cast/shared). */
const { DOWNLOAD_PAGE, PRIVACY_PAGE } = lib;

/**
 * Reads About's Updates row: its name, help, note, Button and where the Button ends against
 * the card's end edge.
 * @param {import('./lib.mjs').Target} o - The options page
 * @returns {Promise<object|null>} The row's facts, or null when it is missing
 */
const updatesRow = (o) =>
  o.eval(
    `
    const about = document.getElementById('about');
    const row = [...about.querySelectorAll('[data-setrow]')]
      .find((r) => r.querySelector('p')?.innerText.trim() === args.updates);
    if (!row) return null;
    const b = row.querySelector('button');
    const ps = [...row.querySelectorAll(':scope > p')].map((p) => p.innerText.trim());
    const cs = getComputedStyle(about);
    const edge = about.getBoundingClientRect().right - parseFloat(cs.paddingInlineEnd)
      - parseFloat(cs.borderInlineEndWidth);
    return {
      button: b.innerText.trim(), disabled: b.disabled, help: ps[0], note: ps[1] ?? null,
      described: (b.getAttribute('aria-describedby') || '').split(' ').filter(Boolean).length,
      endGap: Math.round((edge - b.getBoundingClientRect().right) * 10) / 10,
      rule: parseFloat(getComputedStyle(row).borderBlockStartWidth),
    };`,
    { updates: lib.t('about_updates') },
  );

/**
 * Saves About alone, in each scheme, for the review sheet.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {string} name - The state's name
 * @param {boolean} dark - The run's scheme, put back afterwards
 */
async function aboutShots(o, name, dark) {
  for (const scheme of [false, true]) {
    await o.scheme(scheme);
    await lib.sleep(300);
    const r = await o.eval(`
      const a = document.getElementById('about');
      a.scrollIntoView({ block: 'center', behavior: 'instant' });
      const r = a.getBoundingClientRect();
      return { x: r.x + scrollX - 8, y: r.y + scrollY - 8, w: r.width + 16, h: r.height + 16 };`);
    const shot = await o.cdp.send('Page.captureScreenshot', {
      format: 'png',
      captureBeyondViewport: true,
      clip: { x: r.x, y: r.y, width: r.w, height: r.h, scale: 1 },
    });
    writeFileSync(
      join(lib.SHOTS, `updates-${name}-${scheme ? 'dark' : 'light'}.png`),
      Buffer.from(shot.data, 'base64'),
    );
  }
  await o.scheme(dark);
}

/**
 * About's Check for updates. The rig loads the extension unpacked, so the row opens the
 * releases page. A store install is then stood in for: before the page loads, the manifest
 * gains an update_url and requestUpdateCheck answers from a list (nothing newer, throttled,
 * then 9.9.9), and the row must say each. Restart is never pressed: it would reload the
 * extension under the rest of the run.
 * @param {object} env - What lib.launch() returned
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {object} t - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} t.check - Records a check
 * @param {boolean} t.dark - The run's scheme
 */
async function updatesPass(env, o, { check, dark }) {
  const settle = async () => {
    for (let i = 0; i < 30; i++) {
      if ((await o.eval(`return document.querySelectorAll('main > section').length`)) >= 6) break;
      await lib.sleep(200);
    }
  };
  const manual = await updatesRow(o);
  check(
    'options: an unpacked copy offers Check for updates, opening the download page',
    manual?.button === lib.t('about_check_for_updates') &&
      manual.help === lib.t('about_updates_manual_hint') &&
      manual.note === null &&
      manual.described === 1 &&
      manual.rule > 0 &&
      Math.abs(manual.endGap) < 1,
    manual,
  );
  await aboutShots(o, 'manual', dark);
  // The address the tab is opened with, not where it lands: the network may not reach the site.
  await env.watchNewTabs();
  await o.click('#about button', lib.t('about_check_for_updates'));
  const opened = await env.newTab();
  check(
    'options: Check for updates opens the download page in a new tab',
    Boolean(opened?.startsWith(DOWNLOAD_PAGE)),
    opened,
  );
  const page = env.ctx.pages().find((x) => x.url().includes('/src/options/'));
  await page?.bringToFront();
  await env.watchNewTabs();
  await o.click('#about button', lib.t('privacy_policy_read'));
  const policy = await env.newTab();
  check(
    'options: Privacy policy opens the policy on the website in a new tab',
    policy === PRIVACY_PAGE,
    policy,
  );
  await page?.bringToFront();

  // ── Stand in for a store install ──
  const { identifier } = await o.cdp.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
      const manifest = chrome.runtime.getManifest();
      const answers = [
        { status: 'no_update' },
        { status: 'throttled' },
        { status: 'update_available', version: '9.9.9' },
      ];
      chrome.runtime.getManifest = () => ({
        ...manifest,
        update_url: 'https://clients2.google.com/service/update2/crx',
      });
      chrome.runtime.requestUpdateCheck = async () => answers.shift() ?? { status: 'no_update' };`,
  });
  await o.cdp.send('Page.reload');
  await lib.sleep(800);
  await settle();
  const store = await updatesRow(o);
  check(
    'options: a store install offers Check for updates, asking the store',
    store?.button === lib.t('about_check_for_updates') &&
      store.help === lib.t('about_updates_store_hint') &&
      store.note === null,
    store,
  );
  for (const want of [lib.t('about_update_latest'), lib.t('about_update_throttled')]) {
    await o.click('#about button', lib.t('about_check_for_updates'));
    await lib.sleep(1400);
    const row = await updatesRow(o);
    check(`options: a store check says "${want}"`, row?.note === want, row);
  }
  await o.click('#about button', lib.t('about_check_for_updates'));
  await lib.sleep(1400);
  const ready = await updatesRow(o);
  const casting = await o.eval(
    `return (await chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' }))?.casts?.length ?? 0`,
  );
  check(
    'options: a version found offers Restart the extension, held while a cast runs',
    ready?.button === lib.t('about_update_restart') &&
      ready.described === 2 &&
      (casting
        ? ready.disabled && ready.note === lib.t('about_update_ready_casting')
        : !ready.disabled && ready.note === lib.t('about_update_ready', { version: '9.9.9' })) &&
      Math.abs(ready.endGap) < 1,
    { ready, casting },
  );
  await aboutShots(o, 'store-ready', dark);
  await o.cdp.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  await o.cdp.send('Page.reload');
  await lib.sleep(800);
  await settle();
}

/**
 * The stored settings, the Reset button's state and where focus is.
 * @param {import('./lib.mjs').Target} o - The options page
 * @returns {Promise<object>} The facts
 */
const resetFacts = (o) =>
  o.eval(
    `
    const s = (await chrome.storage.local.get('extensionSettings')).extensionSettings ?? {};
    const reset = document.querySelector(args.resetAll);
    const d = document.querySelector('dialog[open]');
    const a = document.activeElement;
    return {
      theme: s.theme, audioMode: s.audioMode, keepTabAudible: s.keepTabAudible,
      startCeiling: s.startCeiling, serverUrl: s.serverUrl, useAutoDiscover: s.useAutoDiscover,
      dark: document.documentElement.dataset.theme ?? null,
      resetDisabled: reset?.disabled ?? null,
      dialog: d ? d.querySelector('h2')?.innerText.trim() : null,
      focus: (a?.getAttribute('aria-label') || a?.innerText || a?.tagName || '').trim(),
      focusControl: Boolean(a && a !== document.body && a.matches('button, a[href], input, select')),
    };`,
    { resetAll: RESET_ALL },
  );

/**
 * Settings › Reset: with settings changed (Theme by hand, the rest stored as the page saves
 * them), Reset asks first in the Dialog, starting on Cancel; Cancel changes nothing and gives
 * focus back; Reset puts the defaults back, keeps the companion's address and how it is found,
 * and disables itself. Screenshots the section and the Dialog in the dark theme, then after
 * the reset (Auto, this run's scheme), and the Dialog over the light theme.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {object} t - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} t.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} t.shot - Saves a screenshot
 * @param {number} t.scale - The device scale
 */
async function resetPass(o, { check, shot, scale }) {
  await resize(o, 600, scale, 900);
  await store(o, { audioMode: 'low', keepTabAudible: false, startCeiling: 55 });
  await lib.sleep(400);
  await o.click('label', lib.t('appearance_theme_dark'));
  await lib.sleep(600);
  const before = await resetFacts(o);
  check(
    'options: Reset is enabled once a setting differs from its default',
    before.resetDisabled === false && before.theme === 'dark',
    before,
  );
  await o.eval(
    `document.querySelector(args.resetAll).scrollIntoView({ block: 'center', behavior: 'instant' })`,
    { resetAll: RESET_ALL },
  );
  await lib.sleep(300);
  await shot(o, '12-options-reset-dark');

  await o.click(RESET_ALL);
  await lib.sleep(500);
  let d = await resetFacts(o);
  check(
    'options: Reset all settings asks first in the Dialog, starting on Cancel',
    d.dialog === lib.t('reset_all') && d.focus === lib.t('cancel'),
    d,
  );
  await shot(o, '13-options-reset-dialog-dark');
  await o.click('dialog[open] button', lib.t('cancel'));
  await lib.sleep(500);
  d = await resetFacts(o);
  check(
    'options: Cancel closes the Dialog, changes nothing and gives focus back to Reset',
    d.dialog === null &&
      d.focus === lib.t('reset_all') &&
      d.theme === 'dark' &&
      d.audioMode === 'low' &&
      d.startCeiling === 55,
    d,
  );

  await o.click(RESET_ALL);
  await lib.sleep(500);
  await o.click('dialog[open] button', lib.t('reset'));
  await lib.sleep(1000);
  const after = await resetFacts(o);
  check(
    'options: Reset puts every setting back to its default',
    after.dialog === null &&
      after.theme === 'auto' &&
      after.audioMode === 'high' &&
      after.keepTabAudible === true &&
      after.startCeiling === 30,
    after,
  );
  check(
    "options: Reset keeps the companion's address and how it is found",
    after.serverUrl === before.serverUrl && after.useAutoDiscover === before.useAutoDiscover,
    { before, after },
  );
  check(
    'options: after a reset, Reset is disabled and focus lands on a control',
    after.resetDisabled === true && after.focusControl,
    after,
  );
  await shot(o, '14-options-reset-done');

  await o.click('label', lib.t('appearance_theme_light'));
  await lib.sleep(600);
  await o.click(RESET_ALL);
  await lib.sleep(500);
  await shot(o, '15-options-reset-dialog-light');
  await o.key('Escape');
  await lib.sleep(400);
  await o.click('label', lib.t('appearance_theme_auto'));
  await lib.sleep(400);
}

/**
 * Reads About's Introduction row: its name, help, note and Button.
 * @param {import('./lib.mjs').Target} o - The options page
 * @returns {Promise<object|null>} The row's facts, or null when it is missing
 */
const introductionRow = (o) =>
  o.eval(
    `
    const about = document.getElementById('about');
    const row = [...about.querySelectorAll('[data-setrow]')]
      .find((r) => r.querySelector('p')?.innerText.trim() === args.introduction);
    if (!row) return null;
    const b = row.querySelector('button');
    const ps = [...row.querySelectorAll(':scope > p')].map((p) => p.innerText.trim());
    const cs = getComputedStyle(about);
    const edge = about.getBoundingClientRect().right - parseFloat(cs.paddingInlineEnd)
      - parseFloat(cs.borderInlineEndWidth);
    return {
      button: b.innerText.trim(), help: ps[0], note: ps[1] ?? null,
      described: (b.getAttribute('aria-describedby') || '').split(' ').filter(Boolean).length,
      endGap: Math.round((edge - b.getBoundingClientRect().right) * 10) / 10,
    };`,
    { introduction: lib.t('about_introduction') },
  );

/**
 * What the options page and the popup keep in storage: the onboarding, and the settings and
 * saved sets Show again must leave alone.
 * @param {import('./lib.mjs').Target} o - The options page
 * @returns {Promise<object>} The stored values, the latter two as JSON
 */
const stored = (o) =>
  o.eval(`
    const all = await chrome.storage.local.get(null);
    const rest = Object.fromEntries(Object.entries(all).filter(([k]) => k !== 'extensionOnboarding'));
    return { onboarding: all.extensionOnboarding ?? null, rest: JSON.stringify(rest) };`);

/**
 * Whether the popup shows the onboarding on its first step.
 * @param {import('./lib.mjs').Target} p - The popup
 * @returns {Promise<object>} What it shows
 */
const firstStep = (p) =>
  p.eval(
    `
    const text = document.body.innerText;
    return {
      welcome: text.includes(args.welcome),
      step1: document.body.innerHTML.includes(args.step1),
      skip: text.includes(args.skip),
    };`,
    {
      welcome: lib.t('onboarding.welcome.title'),
      step1: lib.t('onboarding.step_of', { current: 1, total: 4 }),
      skip: lib.t('onboarding.skip'),
    },
  );

/**
 * About's Show again. Pressed, it must reset the onboarding (and nothing else) and open the
 * popup on the onboarding's first step; skipping there must mark it skipped again, as the
 * first time. Then the browser is made to refuse openPopup: the row must say to open Thaumic
 * Cast from the toolbar, the popup opened from the toolbar must start the onboarding, and
 * skipping it must clear the note. The onboarding ends skipped, as the run found it.
 * @param {object} env - What lib.launch() returned
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {object} t - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} t.check - Records a check
 * @param {boolean} t.dark - The run's scheme
 */
async function introductionPass(env, o, { check, dark }) {
  const page = env.ctx.pages().find((x) => x.url().includes('/src/options/'));
  const row = await introductionRow(o);
  check(
    'options: About offers Introduction, Show again',
    row?.button === lib.t('about_introduction_show') &&
      row.help === lib.t('about_introduction_hint') &&
      row.note === null &&
      row.described === 1 &&
      Math.abs(row.endGap) < 1,
    row,
  );
  const before = await stored(o);
  // No popup left open from earlier, so the one found after the press is the one it opened.
  for (const t of (await env.targets()).filter((x) => x.url.includes('/src/popup/index.html'))) {
    await fetch(`http://127.0.0.1:${env.port}/json/close/${t.id}`).catch(() => {});
  }
  await page?.bringToFront();
  await lib.sleep(400);
  await o.click('#about button', lib.t('about_introduction_show'));
  let p = await env.attach('/src/popup/index.html').catch(() => null);
  const after = await stored(o);
  check(
    'options: Show again resets the onboarding and leaves settings and sets alone',
    before.onboarding?.completed === true &&
      after.onboarding?.completed === false &&
      after.onboarding?.skipped === false &&
      after.rest === before.rest,
    { before: before.onboarding, after: after.onboarding, same: after.rest === before.rest },
  );
  check('options: Show again opens the popup', Boolean(p));
  if (p) {
    await p.scheme(dark);
    await lib.sleep(1200);
    const first = await firstStep(p);
    check(
      'popup: opened from Show again, it starts the onboarding at step 1',
      first.welcome && first.step1 && first.skip,
      first,
    );
    await p.shot('introduction-popup');
    await p.click('button', lib.t('onboarding.skip'));
    await lib.sleep(800);
    const skipped = await stored(o);
    check(
      'popup: skipping the onboarding again marks it skipped, as the first time',
      skipped.onboarding?.completed === true && skipped.onboarding?.skipped === true,
      skipped.onboarding,
    );
    p.close();
  }
  const row2 = await introductionRow(o);
  check('options: with the popup opened, the row adds no note', row2?.note === null, row2);

  // ── A browser that cannot open the popup from here ──
  await page?.bringToFront();
  await o.eval(`chrome.action.openPopup = async () => {
    throw new Error('Could not find an active browser window.');
  }`);
  await o.click('#about button', lib.t('about_introduction_show'));
  await lib.sleep(800);
  const refused = await introductionRow(o);
  const reset = await stored(o);
  check(
    'options: when the popup cannot open, the row says to open it from the toolbar',
    refused?.note === lib.t('about_introduction_toolbar') &&
      refused.described === 2 &&
      reset.onboarding?.completed === false,
    { refused, onboarding: reset.onboarding },
  );
  await aboutShots(o, 'introduction-toolbar', dark);
  p = await env.popup({ dark });
  const first = await firstStep(p);
  check(
    'popup: opened from the toolbar after the note, it starts the onboarding at step 1',
    first.welcome && first.step1 && first.skip,
    first,
  );
  await p.click('button', lib.t('onboarding.skip'));
  await lib.sleep(800);
  p.close();
  const cleared = await introductionRow(o);
  check(
    'options: skipping the onboarding clears the toolbar note',
    cleared?.note === null && (await stored(o)).onboarding?.skipped === true,
    cleared,
  );
  await page?.bringToFront();
  await o.cdp.send('Page.reload');
  await lib.sleep(1200);
}

/**
 * Low delay, in Finer points, on a stereo PCM cast (Luxurious): on, Audio's readout says so in
 * place of the smoothing and Advanced hides Smoothing, with Video sync on as well. In mono the
 * Switch is disabled, keeps its position and says why, and the readout is as it was, but not
 * under browser-wide capture.
 * Video sync is stored, not clicked: its Switch asks the browser for access first.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {object} t - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} t.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} t.shot - Saves a screenshot
 */
async function lowDelayPass(o, { check, shot }) {
  const notes = ['low_delay_needs_pcm', 'low_delay_needs_companion'];
  const facts = async () => {
    const row = await o.eval(
      `
      const rowOf = (name) => [...document.querySelectorAll('[data-setrow]')]
        .find((r) => r.innerText.trim().startsWith(name));
      const isOn = (row) =>
        row.querySelector('button[role=switch]').getAttribute('aria-checked') === 'true';
      const row = rowOf(args.name);
      row.scrollIntoView({ block: 'center', behavior: 'instant' });
      return {
        on: isOn(row),
        disabled: row.querySelector('button[role=switch]').disabled,
        text: row.innerText,
        videoSync: isOn(rowOf(args.videoSync)),
        smoothing: Boolean(document.getElementById('audio-smoothing')),
      };`,
      { name: lib.t('low_delay_enable'), videoSync: lib.t('video_sync_enable') },
    );
    const lists = await readouts(o, lib.t('audio_section_title'));
    return {
      on: row.on,
      disabled: row.disabled,
      note: notes.find((key) => row.text.includes(lib.t(key))) ?? null,
      videoSync: row.videoSync,
      smoothing: row.smoothing,
      terms: lists.flatMap((l) => l.rows.map((r) => r.term)),
    };
  };
  // The page takes a stored or clicked setting a moment later.
  const comesTo = async (name, ok) => {
    let seen;
    await lib.until(async () => ok((seen = await facts())));
    check(name, ok(seen), seen);
  };
  // Once the Switch has slid to its place.
  const settledShot = async (step) => {
    await lib.sleep(400);
    await shot(o, step);
  };
  const says = (f, key) => f.terms.includes(lib.t(key));
  const asUsual = (f) => !says(f, 'audio_low_delay') && says(f, 'audio_added_delay') && f.smoothing;
  const lowDelay = (f) =>
    says(f, 'audio_low_delay') &&
    !says(f, 'audio_smoothing') &&
    !says(f, 'audio_added_delay') &&
    !f.smoothing;

  await store(o, { audioMode: 'high' });
  await comesTo(
    'options: Low delay is off and free to turn on, on a stereo PCM cast',
    (f) => !f.on && !f.disabled && f.note === null && asUsual(f),
  );
  await clickSwitch(o, lib.t('low_delay_enable'));
  await comesTo(
    "options: with Low delay on, Audio's readout says so, without the smoothing",
    (f) => f.on && !f.disabled && f.note === null && lowDelay(f),
  );
  await store(o, { videoSyncEnabled: true });
  await comesTo(
    'options: Low delay stays on, and free to turn off, with Video sync on',
    (f) => f.videoSync && f.on && !f.disabled && f.note === null && lowDelay(f),
  );
  await settledShot('11-options-low-delay-video-sync');
  // Mono is what no preset sends; a preset may fall back to PCM where the browser lacks its codec.
  const custom = await o.eval(
    `return (await chrome.storage.local.get('extensionSettings')).extensionSettings.customAudioSettings`,
  );
  const mono = { ...custom, codec: 'pcm', channels: 1 };
  await store(o, { audioMode: 'custom', customAudioSettings: mono });
  await comesTo(
    'options: on a mono PCM cast, Low delay is disabled and says what it needs',
    (f) => f.on && f.disabled && f.note === 'low_delay_needs_pcm' && asUsual(f),
  );
  // Captured whole, the browser is cast as stereo PCM, whatever is chosen.
  await store(o, { captureMode: 'browser' });
  await comesTo(
    'options: under browser-wide capture Low delay is on whatever Quality says',
    (f) => f.on && !f.disabled && f.note === null && lowDelay(f),
  );
  await store(o, {
    audioMode: 'high',
    customAudioSettings: custom,
    captureMode: 'tab',
    videoSyncEnabled: false,
  });
  await clickSwitch(o, lib.t('low_delay_enable'));
  await comesTo(
    'options: Low delay turned off leaves Audio as it was',
    (f) => !f.on && !f.disabled && asUsual(f),
  );
}

/**
 * Finer points as Chrome on Windows has it, which encodes AAC too, beside a desktop app that can
 * capture it, all three stood in for (§11 call 116). A cast that is not PCM disables Video sync. Browser-wide capture is above what it
 * disables, and switching it moves nothing under the pointer, though a Notice further up the
 * page comes and goes with it.
 * @param {import('./lib.mjs').Target} o - The options page
 * @param {object} t - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} t.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} t.shot - Saves a screenshot
 */
async function windowsPass(o, { check, shot }) {
  const reload = async () => {
    await o.eval(`await chrome.storage.session.remove('codecSupportCache')`);
    await o.cdp.send('Page.reload');
    await lib.sleep(1200);
  };
  const capture = lib.t('capture_mode_browser_enable');
  const sync = lib.t('video_sync_enable');
  const awake = lib.t('keep_tab_audible_enable');
  const rows = () =>
    o.eval(
      `return args.names.map((name) => {
        const row = [...document.querySelectorAll('[data-setrow]')]
          .find((r) => r.innerText.trim().startsWith(name));
        const sw = row.querySelector('button[role=switch]');
        return { on: sw.ariaChecked === 'true', disabled: sw.disabled, text: row.innerText,
          top: Math.round(sw.getBoundingClientRect().top) };
      })`,
      { names: [capture, sync, awake] },
    );
  const comesTo = async (name, ok) => {
    let seen;
    await lib.until(async () => ok(...(seen = await rows())));
    check(name, ok(...seen), seen);
  };
  const says = (row, key) => row.disabled && row.text.includes(lib.t(key));

  const { identifier } = await o.cdp.send('Page.addScriptToEvaluateOnNewDocument', {
    source: `
      const agent = navigator.userAgent.replace(/\\([^)]*\\)/, '(Windows NT 10.0; Win64; x64)');
      Object.defineProperties(navigator, {
        userAgent: { get: () => agent },
        userAgentData: { get: () => ({ brands: [{ brand: 'Google Chrome' }] }) },
      });
      AudioEncoder.isConfigSupported = async (config) => ({ supported: true, config });
      const send = chrome.runtime.sendMessage.bind(chrome.runtime);
      chrome.runtime.sendMessage = async (...args) => {
        const answer = await send(...args);
        return answer && 'browserCapture' in answer
          ? { ...answer, appType: 'desktop', browserCapture: true }
          : answer;
      };`,
  });
  await store(o, { audioMode: 'low', videoSyncEnabled: true });
  await reload();
  await comesTo(
    'options: a cast that is not PCM disables Video sync, which stays on and says what it needs',
    (_, s, a) => s.on && says(s, 'video_sync_needs_pcm') && !a.disabled,
  );
  await store(o, { captureMode: 'browser' });
  await comesTo(
    'options: Browser-wide capture stands above what it disables',
    (c, s, a) =>
      [c, s, a].every((row) => row.on) &&
      says(s, 'not_used_browser_capture') &&
      says(a, 'not_used_browser_capture') &&
      c.top < s.top &&
      s.top < a.top,
  );
  const at = await showSwitch(o, capture);
  await lib.sleep(400);
  await shot(o, '11-options-windows-browser-capture');
  const [before] = await rows();
  await o.clickAt(at);
  await comesTo(
    `options: switching Browser-wide capture leaves its Switch where it is (${before.top})`,
    (c, s, a) => !c.on && !a.disabled && Math.abs(c.top - before.top) <= 1,
  );
  await store(o, { audioMode: 'high', videoSyncEnabled: false });
  await o.cdp.send('Page.removeScriptToEvaluateOnNewDocument', { identifier });
  await reload();
}

/**
 * Runs the options page pass.
 * @param {object} env - What lib.launch() returned
 * @param {object} t - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} t.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} t.shot - Saves a screenshot
 * @param {boolean} t.dark - Dark, else light
 * @param {number} t.scale - The device scale
 * @returns {Promise<string[]>} Console problems the page logged
 */
export async function optionsPass(env, { check, shot, dark, scale }) {
  const o = await env.options();
  await o.scheme(dark);
  const page = env.ctx.pages().find((x) => x.url().includes('/src/options/'));
  await page?.bringToFront();
  const ready = async () =>
    (await o.eval(`return document.querySelectorAll('main > section').length`)) >= ORDER.length;
  for (let i = 0; i < 30 && !(await ready()); i++) await lib.sleep(200);

  // ── The layout at every window ─────────────────────────────────────────
  for (const width of WIDTHS) {
    await resize(o, width, scale);
    const f = await layout(o);
    const tag = `${width}`;
    check(
      `options ${tag}: the sections in the drawing's order, Language hidden`,
      JSON.stringify(f.sections.map((s) => s.title)) === JSON.stringify(ORDER),
      f.sections.map((s) => s.title),
    );
    check(
      `options ${tag}: one content column, at most 40rem, nothing wider than the window`,
      new Set(f.sections.map((s) => `${s.left}:${s.right}`)).size === 1 &&
        f.column <= 640 &&
        f.overflow <= 0,
      { column: f.column, overflow: f.overflow, edges: f.sections.map((s) => [s.left, s.right]) },
    );
    check(
      `options ${tag}: the document is the one scroller`,
      f.scrollers.length === 0,
      f.scrollers,
    );
    const rules = f.sections
      .map((s) => ({ title: s.title, head: s.headRule, wrong: wrongRules(s.items) }))
      .filter((s) => s.head !== 0 || s.wrong.length);
    check(
      `options ${tag}: a rule between items, none under a heading or round a Notice`,
      rules.length === 0,
      rules,
    );
    // From a 25rem card the rows share one control edge, the card's end edge (the page's
    // column never reaches the 45rem help track); under it each row still ends on that edge.
    const edges = f.sections
      .filter((s) => s.ends.length)
      .map((s) => ({ title: s.title, edge: s.edge, ends: s.ends }))
      .filter((s) => s.ends.some((e) => Math.abs(e - s.edge) > 1));
    check(
      `options ${tag}: every row's control ends on the card's end edge`,
      edges.length === 0,
      edges,
    );
    const audio = f.sections.find((s) => s.title === lib.t('audio_section_title'));
    const columns = new Set(audio?.radios ?? []).size;
    const want = audio && audio.tracks ? 2 : 1;
    check(
      `options ${tag}: Quality reads ${want === 2 ? 'two by two' : 'in one column'}`,
      audio?.radios.length === 4 && columns === want && (width < 600 || want === 2),
      { radios: audio?.radios, tracks: audio?.tracks },
    );
    check(
      `options ${tag}: Quality runs from Economical to Luxurious, then Bespoke`,
      audio?.choices.join() ===
        ['audio_mode_low', 'audio_mode_mid', 'audio_mode_high', 'audio_mode_custom']
          .map((k) => lib.t(k))
          .join(),
      audio?.choices,
    );
    // From a 25rem card Theme's control sits on its name's line, on the card's end edge, as
    // the drawing has it; in a compact card it stacks under the help.
    const appearance = f.sections.find((s) => s.title === lib.t('appearance_section_title'));
    const theme = appearance?.wide.find((w) => w.name === lib.t('appearance_theme'));
    check(
      `options ${tag}: Theme's control ${appearance?.tracks ? 'sits on its line, on the end edge' : 'stacks under its help'}`,
      Boolean(theme) &&
        (appearance.tracks
          ? theme.oneLine && Math.abs(theme.right - appearance.edge) <= 1
          : !theme.oneLine),
      { theme, edge: appearance?.edge, tracks: appearance?.tracks },
    );
    const finer = f.sections.find((s) => s.title === lib.t('advanced_section_title'));
    check(
      `options ${tag}: Start no louder than comes first in Finer points`,
      finer?.first === lib.t('start_ceiling_enable'),
      finer?.first,
    );
    // The readouts are ruled rows with every value on the card's end edge, term and value on
    // one line whenever they fit (M-dl, §11 call 96): Luxurious's "For the next tab cast",
    // and About.
    for (const title of [lib.t('audio_section_title'), lib.t('about_section_title')]) {
      const lists = await readouts(o, title);
      const wrong = wrongReadout(lists);
      check(
        `options ${tag}: ${title}'s readout is ruled rows, every value on the end edge`,
        lists.length === 1 && lists[0].rows.length >= 2 && wrong.length === 0,
        { rows: lists.map((l) => l.rows.length), wrong },
      );
      if (title === lib.t('audio_section_title') && width >= 600) {
        const split = lists[0]?.rows.filter((row) => !row.oneLine).map((row) => row.term);
        check(
          `options ${tag}: every row of the Audio readout is on one line`,
          split?.length === 0,
          split,
        );
      }
    }
    const h = await o.eval('return document.documentElement.scrollHeight');
    await resize(o, width, scale, h);
    await shot(o, `11-options-${tag}`);
    await resize(o, width, scale);
  }

  // ── Bespoke, with Advanced open ────────────────────────────────────────
  await resize(o, 600, scale);
  const mode = await o.eval(
    `return document.querySelector('input[name=audioMode]:checked')?.closest('label')?.innerText.split('\\n')[0] ?? null`,
  );
  await o.click('label', lib.t('audio_mode_custom'));
  await lib.sleep(800);
  await o.click('summary', lib.t('audio_advanced'));
  await lib.sleep(800);
  // Inside Advanced, each row's control (its drawn box) and help: the wide Select for falling
  // behind among the narrow ones. Its help must end where theirs do.
  const advancedRowsSrc = `const advancedRows = (panel) =>
    [...panel.querySelectorAll(':scope > [data-setrow]')].map((row) => {
      const c = row.querySelector('select').parentElement.getBoundingClientRect();
      return {
        width: row.dataset.width,
        start: Math.round(c.left),
        end: Math.round(c.right),
        help: Math.round(row.querySelector('p[id$="-help"]')?.getBoundingClientRect().right ?? 0),
      };
    });`;
  const bespoke = await o.eval(
    `
    ${advancedRowsSrc}
    const px = (v) => parseFloat(v) || 0;
    const s = [...document.querySelectorAll('main > section')].find((x) => x.querySelector('h2').innerText === args.audio);
    const r = s.getBoundingClientRect(), cs = getComputedStyle(s);
    const edge = r.right - px(cs.paddingInlineEnd) - px(cs.borderInlineEndWidth);
    const details = s.querySelector('details');
    const panel = details?.querySelector('summary + *');
    const rows = [...s.querySelectorAll('[data-setrow]:not([data-width=wide]) select')];
    return {
      open: !!details?.open,
      h3: s.querySelector('[data-settings-grid] > h3')?.innerText,
      selects: rows.length,
      ends: rows.map((c) => Math.round(c.getBoundingClientRect().right * 10) / 10),
      edge: Math.round(edge * 10) / 10,
      panelRules: panel ? [...panel.children].map((c) => px(getComputedStyle(c).borderBlockStartWidth)) : [],
      inner: panel ? advancedRows(panel) : [],
    };`,
    { audio: lib.t('audio_section_title') },
  );
  // Bespoke's readout rows sit among the Select rows: their values end where the Selects do.
  const bespokeReadout = await readouts(o, lib.t('audio_section_title'));
  const bespokeWrong = wrongReadout(bespokeReadout);
  check(
    "options Bespoke: the readout's values end on the Selects' end edge, ruled like the rows",
    bespokeReadout.length === 1 &&
      bespokeReadout[0].rows.length >= 3 &&
      bespokeWrong.length === 0 &&
      bespoke.ends.every((e) => Math.abs(e - bespoke.edge) <= 1),
    { wrong: bespokeWrong, ends: bespoke.ends, edge: bespoke.edge },
  );
  await o.eval(
    `document.querySelector('details[open]')?.scrollIntoView({ block: 'center', behavior: 'instant' })`,
  );
  await shot(o, '11-options-bespoke');
  check(
    'options Bespoke: the Selects under a subheading, Advanced open, every control on the card edge',
    bespoke.open &&
      bespoke.selects >= 4 &&
      bespoke.ends.every((e) => Math.abs(e - bespoke.edge) <= 1),
    bespoke,
  );
  check(
    'options Bespoke: rows inside Advanced are ruled, with none under its summary',
    bespoke.panelRules.length >= 2 &&
      bespoke.panelRules[0] === 0 &&
      bespoke.panelRules.slice(1).every((r) => r > 0),
    bespoke.panelRules,
  );
  // The owner's report: the wide row's help ran to the card's end while the narrow rows' help
  // ended before the control column. At the 1200 and 600 px windows every row's help ends on
  // one edge, before every narrow control, and every control ends on the card's end edge.
  for (const width of [1200, 600]) {
    await resize(o, width, scale);
    await lib.sleep(300);
    const adv = await o.eval(
      `
      ${advancedRowsSrc}
      const px = (v) => parseFloat(v) || 0;
      const s = [...document.querySelectorAll('main > section')].find((x) => x.querySelector('h2').innerText === args.audio);
      const r = s.getBoundingClientRect(), cs = getComputedStyle(s);
      return {
        edge: Math.round(r.right - px(cs.paddingInlineEnd) - px(cs.borderInlineEndWidth)),
        rows: advancedRows(s.querySelector('details summary + *')),
      };`,
      { audio: lib.t('audio_section_title') },
    );
    const helps = adv.rows.map((r) => r.help);
    const narrowStart = Math.min(...adv.rows.filter((r) => r.width !== 'wide').map((r) => r.start));
    check(
      `options Bespoke ${width}: every row in Advanced, the wide one too, ends its help on one edge`,
      adv.rows.length >= 3 &&
        adv.rows.some((r) => r.width === 'wide') &&
        Math.max(...helps) - Math.min(...helps) <= 1 &&
        helps.every((h) => h < narrowStart) &&
        adv.rows.every((r) => Math.abs(r.end - adv.edge) <= 1),
      adv,
    );
  }
  await resize(o, 600, scale);
  if (mode) await o.click('label', mode);
  await lib.sleep(600);

  // ── A Notice in a section keeps its own padding ────────────────────────
  // "Enter the address" with nothing saved shows a warning Notice between the choice and the
  // field. Every Notice in a section keeps its own padding (the section's rule reset once
  // took its top padding; a dismissible one's end is narrower by design), its glyph sits
  // inside that padding on the first line, it is the section's gap from its neighbours with
  // no rule, and it spans the fields' inline edges.
  await o.click('label', lib.t('server_custom_url'));
  await lib.sleep(800);
  const notices = await o.eval(`
    const px = (v) => parseFloat(v) || 0;
    return [...document.querySelectorAll('[data-settings-grid="section"] > [data-notice]')].map((n) => {
      const grid = n.parentElement, cs = getComputedStyle(n), r = n.getBoundingClientRect();
      const g = n.firstElementChild.getBoundingClientRect(), gr = grid.getBoundingClientRect();
      const words = n.querySelector('p').getBoundingClientRect();
      const prev = n.previousElementSibling?.getBoundingClientRect();
      const next = n.nextElementSibling?.getBoundingClientRect();
      const r1 = (v) => Math.round(v * 10) / 10;
      return {
        // The first 40 characters: enough to tell the Notice, short in the report.
        text: n.innerText.slice(0, 40),
        pad: [cs.paddingBlockStart, cs.paddingInlineEnd, cs.paddingBlockEnd, cs.paddingInlineStart].map(px),
        glyph: { start: r1(g.left - r.left), top: r1(g.top - r.top), line: r1(words.top - r.top) },
        gap: px(getComputedStyle(grid).rowGap),
        above: prev ? r1(r.top - prev.bottom) : null,
        below: next ? r1(next.top - r.bottom) : null,
        edges: [r1(r.left - gr.left), r1(gr.right - r.right)],
      };
    });`);
  await o.eval(
    `document.querySelector('[data-settings-grid] > [data-notice]')?.scrollIntoView({ block: 'center', behavior: 'instant' })`,
  );
  await shot(o, '11-options-address-missing');
  const badNotices = notices.filter(
    (n) =>
      n.pad[0] <= 0 ||
      n.pad[0] !== n.pad[2] ||
      n.pad[1] <= 0 ||
      n.pad[3] <= 0 ||
      n.glyph.start !== n.pad[3] ||
      n.glyph.top !== n.pad[0] ||
      n.glyph.line !== n.pad[0] ||
      (n.above !== null && n.above !== n.gap) ||
      (n.below !== null && n.below !== n.gap) ||
      n.edges.some((e) => e !== 0),
  );
  check(
    'options: a Notice in a section keeps its padding, its glyph inside it, the gap round it',
    notices.some((n) => n.text === lib.t('server_url_missing').slice(0, 40)) &&
      badNotices.length === 0,
    notices,
  );
  await o.click('label', lib.t('server_auto_discover'));
  await lib.sleep(600);

  // ── About's Show again ─────────────────────────────────────────────────
  // Before a setting is switched below: under xvfb the window loses focus for good once Video
  // sync is toggled, and openPopup then finds no active window.
  await introductionPass(env, o, { check, dark });

  // ── Nothing moves when a setting saves ─────────────────────────────────
  // A closed Dialog is in no layout (and an open one is in the top layer), so it is left out.
  const tops = () =>
    o.eval(`return [...document.querySelectorAll('main > :not([data-sticky-bar], dialog)')].map((e) =>
      Math.round(e.getBoundingClientRect().top + scrollY))`);
  const before = await tops();
  await clickSwitch(o, lib.t('video_sync_enable'));
  await lib.sleep(800);
  const saved = await tops();
  await clickSwitch(o, lib.t('video_sync_enable'));
  await lib.sleep(800);
  check(
    'options: a setting saves without moving anything on the page',
    JSON.stringify(before) === JSON.stringify(saved) &&
      !(await o.text()).includes(lib.t('error_save_settings')),
    { before, saved },
  );

  // ── Low delay (§11 call 115), and what stops what (call 116) ───────────
  await lowDelayPass(o, { check, shot });
  await windowsPass(o, { check, shot });

  // ── The Toast's bar: sticky, 0 tall without a Toast, never over focus ──
  await resize(o, 400, scale, 640);
  const bar = () =>
    o.eval(`const b = document.querySelector('[data-sticky-bar]').getBoundingClientRect();
      return { h: b.height, top: b.top, bottom: b.bottom, vh: innerHeight,
        pad: parseFloat(getComputedStyle(document.documentElement).scrollPaddingBlockEnd) }`);
  const empty = await bar();
  const removable = await o.eval(
    `return [...document.querySelectorAll('button[aria-label^="Remove "]')].map((b) => b.getAttribute('aria-label'))`,
  );
  check('options: the bar is mounted and 0 tall without a Toast', empty.h === 0, empty);
  if (removable.length) {
    await o.click(`button[aria-label="${removable[0]}"]`);
    await lib.sleep(600);
    const shown = await bar();
    // A control the scroll leaves under the bar: focusing it must bring it clear of the bar.
    const under = await o.eval(`
      const bar = document.querySelector('[data-sticky-bar]').getBoundingClientRect();
      const sw = [...document.querySelectorAll('button[role=switch]')][0];
      scrollTo({ top: sw.getBoundingClientRect().top + scrollY - bar.top + 4, behavior: 'instant' });
      const at = sw.getBoundingClientRect();
      sw.focus();
      await new Promise((r) => setTimeout(r, 400));
      const now = sw.getBoundingClientRect(), b = document.querySelector('[data-sticky-bar]').getBoundingClientRect();
      return { wasUnder: at.bottom > bar.top, bottom: now.bottom, barTop: b.top };`);
    await shot(o, '11-options-toast');
    check(
      'options: the Toast sticks to the window end and the end padding follows it (2.4.11)',
      shown.h > 0 &&
        Math.abs(shown.bottom - shown.vh) < 1 &&
        Math.abs(shown.pad - (shown.h + 8)) < 1,
      shown,
    );
    check(
      'options: a focused control is never under the Toast',
      under.wasUnder && under.bottom <= under.barTop + 0.5,
      under,
    );
    await o.click('button', lib.t('undo'));
    await lib.sleep(800);
    const gone = await bar();
    check('options: after Undo the bar is 0 tall again', gone.h === 0, gone);
  } else {
    check('options: a saved set to remove for the Toast', false, 'no saved set');
  }

  // ── Reset all settings (§11 call 101) ──────────────────────────────────
  await resetPass(o, { check, shot, scale });

  // ── About's Check for updates ──────────────────────────────────────────
  await resize(o, 600, scale);
  await updatesPass(env, o, { check, dark });

  // ── The popup's marked Settings opens About ────────────────────────────
  await resize(o, 600, scale, 640);
  await o.eval(`scrollTo({ top: 0, behavior: 'instant' }); location.hash = 'about'`);
  await lib.sleep(900);
  const about = await o.eval(
    `const r = document.getElementById('about').getBoundingClientRect();
    const end = scrollY + innerHeight >= document.documentElement.scrollHeight - 1;
    return { top: r.top, bottom: r.bottom, vh: innerHeight, end }`,
  );
  // At its scroll padding from the top, or as near as the page's end lets it come, in view.
  check(
    'options: #about brings About into view, clear of the top',
    about.top >= 0 && about.bottom <= about.vh && (about.top < 60 || about.end),
    about,
  );
  await o.eval(`history.replaceState(null, '', location.pathname)`);

  const problems = [...o.problems];
  o.close();
  await page?.close();
  return problems;
}
