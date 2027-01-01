// The scripted real-extension pass: the built extension in real Chromium, its real toolbar
// popup, against the real companion on the fake household (run.sh starts both). It walks the
// popup through what reviews of the screenshot harness and the catalogue missed, checks each
// outcome, and saves a screenshot per step. Exit 1 on any failure. See README.md.
import * as lib from './lib.mjs';
import { lowDelayPass } from './low-delay.mjs';
import { clickSwitch, optionsPass, resize, store } from './options.mjs';
import { choose as chooseRooms, lastCastPass, pickerRows, roomsPass } from './rooms.mjs';

const { check, until } = lib;
const scale = Number(process.env.SCALE ?? 1);
const dark = process.env.SCHEME === 'dark';
const tag = `${scale === 1 ? '100' : Math.round(scale * 100)}-${dark ? 'dark' : 'light'}`;

/**
 * What was seen, without what is the same as the one before it.
 * @template T
 * @param {T[]} seen - What was seen, in order
 * @returns {T[]} The first, and each change
 */
const changes = (seen) =>
  seen.filter((now, i) => JSON.stringify(now) !== JSON.stringify(seen[i - 1]));

/**
 * Saves a screenshot named for this step and this run's scale and scheme.
 * @param {import('./lib.mjs').Target} target - The page
 * @param {string} step - The step's name
 * @returns {Promise<string>} The file
 */
const shot = (target, step) => target.shot(`${step}-${tag}`);

/**
 * Where the CastBar's polite line sits against its button (Cast, or Add in add mode).
 * @param {import('./lib.mjs').Target} target - The popup
 * @returns {Promise<{line: boolean, above?: boolean, l?: number[], c?: number[]}>} The spot
 */
const lineSpot = (target) =>
  target.eval(`const bar = document.querySelector('[data-sticky-bar]');
    const btn = bar && [...bar.querySelectorAll('button')]
      .filter((b) => /Cast|Add \\d/.test(b.innerText)).at(-1);
    const castbar = btn?.closest('[data-sticky-bar] > *');
    const ps = castbar ? [...castbar.querySelectorAll(':scope > p')] : [];
    if (!ps.length) return { line: false };
    const l = ps[0].getBoundingClientRect(), c = btn.getBoundingClientRect();
    // Above in the page, and before Cast in the reading order, so its place never depends on
    // whether the scroller scrolls.
    const before = Boolean(ps[0].compareDocumentPosition(btn) & Node.DOCUMENT_POSITION_FOLLOWING);
    return { line: true, above: l.bottom <= c.top + 0.5 && before, before,
      l: [l.top, l.bottom], c: [c.top, c.bottom] }`);

/** Finds the buttons of the bar at the popup's end, but for a message's X, and names one. */
const BAR = `const nameOf = (b) =>
    b.innerText.trim().split('\\n')[0] || b.getAttribute('aria-label');
  const buttons = [...document.querySelectorAll('[data-sticky-bar] button')]
    .filter((b) => nameOf(b) !== '${lib.t('dismiss')}');`;

/**
 * The buttons of the bar at the popup's end.
 * @param {import('./lib.mjs').Target} page - The popup
 * @returns {Promise<{name: string, off: boolean, busy: boolean}[]>} Each one's name and state
 */
const barOf = (page) =>
  page.eval(`${BAR} return buttons.map((b) => ({ name: nameOf(b), off: b.disabled,
    busy: b.getAttribute('aria-busy') === 'true' }))`);

/**
 * What has focus.
 * @param {import('./lib.mjs').Target} page - The page
 * @returns {Promise<object>} Its tag, name, ring, disclosure state, tile and the trail so far
 */
const focusNow = (page) =>
  page.eval(`const a = document.activeElement;
    return { tag: a.tagName, name: (a.getAttribute('aria-label') || a.innerText).trim(),
      visible: a.matches(':focus-visible'), expanded: a.getAttribute('aria-expanded'), tile: a.closest('[id^="cast-"]')?.innerText ?? '',
      trail: window.focusTrail }`);

/**
 * Waits until focus is on an element.
 * @param {import('./lib.mjs').Target} page - The page
 * @param {string} tag - Its tag
 * @param {string} start - What its name starts with
 * @returns {Promise<object|null>} What has focus, or null when it never got there
 */
const focusOn = (page, tag, start) =>
  until(async () => {
    const now = await focusNow(page);
    return now.tag === tag && now.name.startsWith(start) ? now : null;
  }, 8000);

/**
 * Every cast row's Slider, its inline start and end, its state and whether it has Remove.
 * @param {import('./lib.mjs').Target} target - The popup
 * @returns {Promise<{name: string, busy: boolean, remove: boolean, l: number, r: number}[]>} The rows
 */
const rowColumns = (target) =>
  target.eval(`return [...document.querySelectorAll('[role=group][aria-label]')]
    .map((g) => [g, g.querySelector('input[type=range]')]).filter(([, i]) => i)
    .map(([g, i]) => { const r = i.getBoundingClientRect();
      return { name: g.getAttribute('aria-label'), busy: g.getAttribute('aria-busy') === 'true',
        remove: !!g.querySelector('button[aria-label^="Remove"]'), l: r.left, r: r.right }; })`);

/**
 * Whether every row's Slider starts and ends at one place.
 * @param {{l: number, r: number}[]} rows - The rows
 * @returns {boolean} They line up
 */
const lined = (rows) =>
  Array.isArray(rows) &&
  rows.length > 1 &&
  rows.every((x) => Math.abs(x.l - rows[0].l) <= 0.5 && Math.abs(x.r - rows[0].r) <= 0.5);

/**
 * Where an open tile's Stop sits: from the card's top and end, whether its middle is the head
 * row's (the artwork's), and whether it is on the band.
 * @param {import('./lib.mjs').Target} target - The popup
 * @returns {Promise<{top: number, end: number, row: boolean, onBand: boolean, red: boolean} | null>} The spot
 */
const stopSpot = (target) =>
  target.eval(`const stop = document.querySelector('section button[aria-label^="Stop"]');
    const card = stop?.closest('section');
    const art = card?.querySelector('[class*="artwork"]');
    const band = card?.querySelector('[style*="--art-h"]');
    if (!stop || !art || !band) return null;
    const c = card.getBoundingClientRect(), s = stop.getBoundingClientRect();
    const a = art.getBoundingClientRect(), b = band.getBoundingClientRect();
    return { top: Math.round(s.top - c.top), end: Math.round(c.right - s.right),
      row: Math.abs(s.top + s.height / 2 - (a.top + a.height / 2)) <= 1,
      onBand: s.top >= b.top && s.bottom <= b.bottom && s.right <= b.right,
      red: band.matches('[class*="_red-guard_"]') }`);

const tone = lib.serveTone();
const env = await lib.launch({ profile: `check-${tag}`, scale, dark });
const problems = [];

/**
 * Records every toolbar icon the background sets, and whether Chrome took it. Chrome has no
 * getter for the action's icon and the toolbar is not in a screenshot, so the rig watches the
 * calls the service worker makes and lets each one through to the real chrome.action.setIcon.
 * @returns {Promise<void>} Resolves once watching
 */
const watchIcons = () =>
  env.sw.evaluate(() => {
    if (globalThis.__iconCalls) return;
    const calls = (globalThis.__iconCalls = []);
    const real = chrome.action.setIcon.bind(chrome.action);
    chrome.action.setIcon = (details) => {
      const call = { p16: details.path?.['16'] ?? null, ok: null };
      calls.push(call);
      return real(details).then(
        () => void (call.ok = true),
        (e) => {
          call.ok = String(e?.message ?? e);
          throw e;
        },
      );
    };
  });

/**
 * The 16 px file the background sets: the dark set on a dark toolbar, else the manifest icon
 * and its lit twin.
 * @param {boolean} lit - A cast is running
 * @param {boolean} darkIcon - The dark toolbar's ink
 * @returns {string} The file
 */
const iconFile = (lit, darkIcon) =>
  darkIcon
    ? `icons/action-dark-${lit ? 'lit' : 'idle'}-16.png`
    : `icons/action${lit ? '-lit' : ''}-16.png`;

/**
 * Waits until the last icon set is the one for this state and theme, and Chrome took it.
 * @param {boolean} lit - A cast is running
 * @param {boolean} darkIcon - The dark toolbar's ink
 * @returns {Promise<object|null>} The last call seen
 */
const iconIs = async (lit, darkIcon) => {
  const want = iconFile(lit, darkIcon);
  let last = null;
  await until(async () => {
    last = await env.sw.evaluate(() => globalThis.__iconCalls?.at(-1) ?? null);
    return last?.p16 === want && last.ok === true;
  });
  return last;
};
const iconOk = (last, lit, darkIcon) => last?.p16 === iconFile(lit, darkIcon) && last.ok === true;

try {
  await watchIcons();
  // The household: Bathroom + Office grouped and playing; Office's own level is 23, below
  // the start cap, so joining a cast never changes it; its first RenderingControl event is
  // dropped, as the subscribe race drops it on real speakers.
  await lib.control('/play_music?room=Bathroom');
  await lib.control('/volume?room=Office&v=23');
  await lib.control('/knobs?initial_rc=0');

  const tab = await env.audioTab();
  let p = await env.popup({ dark });

  // ── Onboarding ────────────────────────────────────────────────────────
  await shot(p, '01-onboarding');
  const ground = await p.eval(`return [getComputedStyle(document.documentElement).backgroundColor,
    getComputedStyle(document.body).backgroundColor]`);
  check(
    'the root paints the ground, so its gutters are not white',
    ground[0] === ground[1],
    ground,
  );
  const onboardingFit = await p.eval(`const h = document.documentElement, b = document.body;
    return { clip: getComputedStyle(h).overflowY === 'clip', sh: h.scrollHeight, ch: h.clientHeight,
      bsh: b.scrollHeight, bch: b.clientHeight, max: innerHeight }`);
  check(
    'the onboarding does not scroll in the popup it sized',
    (onboardingFit.clip || onboardingFit.sh <= onboardingFit.ch) &&
      (onboardingFit.bsh <= onboardingFit.bch || onboardingFit.max >= 600),
    onboardingFit,
  );
  const onboardingRow = await p.eval(
    `const b = document.body.getBoundingClientRect();
    const go = [...document.querySelectorAll('button')].find((x) => x.innerText.trim() === args.next);
    const row = go.parentElement.getBoundingClientRect();
    return { vw: innerWidth, body: [b.left, b.right], start: row.left, end: innerWidth - row.right }`,
    { next: lib.t('onboarding.next') },
  );
  check(
    'the onboarding fills the popup and sits between equal margins',
    onboardingRow.body[0] === 0 &&
      Math.abs(onboardingRow.body[1] - onboardingRow.vw) < 1 &&
      Math.abs(onboardingRow.start - onboardingRow.end) < 1,
    onboardingRow,
  );
  // The onboarding is the main popup's frame (L-wizard): one block size on every step, its
  // header row as tall as the PopupHeader, the step in a Card on the main popup's card edges
  // with its parts on the cards' content edge, and Skip and Carry on in a bar with the Cast
  // bar's box. Measured on every step and state, compared with the main popup below.
  const onbGeo = (state) =>
    p.eval(
      `const box = (e) => { const b = e.getBoundingClientRect();
        return { l: b.left, r: b.right, t: b.top, b: b.bottom, h: b.height }; };
      const dialog = document.querySelector('[role=dialog]');
      const shell = dialog.querySelector('[data-scroller]');
      // A frame that is not a PopupShell with its step in a Card fails the checks below.
      const main = shell?.querySelector('main');
      if (!main || !main.firstElementChild?.querySelector('h2')) {
        return { state: args.state, missing: true, vh: innerHeight,
          h: Math.round(box(dialog).h) };
      }
      const head = shell.firstElementChild;
      const card = main.firstElementChild, cs = getComputedStyle(card);
      const c = box(card);
      const cin = { l: c.l + parseFloat(cs.borderLeftWidth) + parseFloat(cs.paddingLeft),
        r: c.r - parseFloat(cs.borderRightWidth) - parseFloat(cs.paddingRight) };
      const step = card.querySelector('h2').closest('div:has(> div > div > h2)');
      const parts = [step.children[0], ...step.children[1].children].map((e) => ({
        what: e.tagName + ':' + e.textContent.trim().slice(0, 24), ...box(e) }));
      const bar = shell.querySelector('[data-sticky-bar]'), bs = getComputedStyle(bar);
      const buttons = [...bar.querySelectorAll('button')];
      const go = buttons.find((b) => /Carry on|That/.test(b.innerText));
      const skip = buttons.find((b) => b.innerText.includes(args.skip));
      // Skip is flush: its words, not its box, sit on the edge.
      const words = document.createRange();
      words.selectNodeContents(skip);
      const back = head.querySelector('button');
      const ind = box(head.querySelector('[role=progressbar]'));
      return { state: args.state, vh: innerHeight, h: Math.round(box(dialog).h),
        head: box(head), back: back ? box(back) : null, ind: (ind.l + ind.r) / 2, card: c, cin, parts,
        bar: { ...box(bar), pt: bs.paddingTop, pb: bs.paddingBottom, bg: bs.backgroundColor },
        go: box(go), skip: box(words), skipBox: box(skip),
        disc: step.children[0].children.length > 1 ? box(step.children[0].firstElementChild) : null,
        title: box(card.querySelector('h2')) }`,
      { skip: lib.t('onboarding.skip'), state },
    );
  const frames = [await onbGeo('welcome')];
  await p.click('button', lib.t('onboarding.next'));
  await until(async () => (await p.text()).includes(lib.part('onboarding.desktop.found')));
  await lib.sleep(800);
  frames.push(await onbGeo('companion found'));
  await shot(p, '01b-onboarding-companion');
  // No companion at the address: the not-found state, then the address given by hand.
  await env.sw.evaluate(() =>
    chrome.storage.local.get('extensionSettings').then((r) =>
      chrome.storage.local.set({
        extensionSettings: {
          ...r.extensionSettings,
          useAutoDiscover: false,
          serverUrl: 'http://127.0.0.1:1',
        },
      }),
    ),
  );
  await lib.sleep(1500);
  p = await env.popup({ dark });
  await p.click('button', lib.t('onboarding.next'));
  const notFound = await until(
    async () => (await p.text()).includes(lib.t('onboarding.desktop.retry_button')),
    30000,
  );
  check('with nothing at the address the companion step says so', Boolean(notFound));
  await lib.sleep(800);
  frames.push(await onbGeo('companion not found'));
  await shot(p, '01c-onboarding-not-found');
  await p.click('summary', lib.t('onboarding.desktop.manual_toggle'));
  await lib.sleep(800);
  frames.push(await onbGeo('companion manual address'));
  await p.eval(`document.querySelector('[role=dialog] input').focus()`);
  await p.type('http://127.0.0.1:49400');
  await shot(p, '01d-onboarding-manual');
  await p.click('button', lib.t('server_test_connection'));
  const manual = await until(
    async () => !(await p.text()).includes(lib.t('onboarding.desktop.retry_button')),
    15000,
  );
  check('the address given by hand connects', Boolean(manual), await p.text());
  await lib.sleep(800);
  frames.push(await onbGeo('companion connected by hand'));
  await shot(p, '01e-onboarding-manual-connected');
  await p.click('button', lib.t('onboarding.next'));
  const speakers = await until(async () => {
    const text = await p.text();
    return (
      text.includes(lib.part('onboarding.speakers.found_other')) && text.includes('Office') && text
    );
  }, 10000);
  await shot(p, '02-onboarding-speakers');
  check(
    'onboarding lists each room and counts rooms',
    /6 rooms answered/.test(speakers) && /\nOffice\n/.test(speakers) && !speakers.includes('+1'),
    speakers,
  );
  frames.push(await onbGeo('speakers'));
  await p.click('button', lib.t('onboarding.next')).catch(() => {});
  await lib.sleep(800);
  frames.push(await onbGeo('ready'));
  await shot(p, '02b-onboarding-ready');
  check(
    'the onboarding popup keeps one block size on every step',
    frames.every((f) => f.vh === frames[0].vh && f.h === frames[0].h),
    frames.map((f) => [f.state, f.vh, f.h]),
  );
  await p.click('button', lib.t('onboarding.finish')).catch(() => {});
  await lib.sleep(1500);
  // Back to finding the companion by itself, for the rest of the walk.
  await env.sw.evaluate(() =>
    chrome.storage.local.get('extensionSettings').then((r) =>
      chrome.storage.local.set({
        extensionSettings: { ...r.extensionSettings, useAutoDiscover: true, serverUrl: null },
      }),
    ),
  );
  await lib.sleep(1500);

  // ── The main popup ────────────────────────────────────────────────────
  p = await env.popup({ dark });
  await shot(p, '03-main');
  const m = await p.eval(lib.METRICS);
  const shell = m.scrollers.find((s) => s.overflowY === 'auto');
  check(
    'header and main share one column',
    m.header && m.main && m.header.x === m.main.x && m.header.w === m.main.w,
    { header: m.header, main: m.main },
  );
  // The main popup's reference: its header, its first card and that card's content edge
  // (where the TabCard's MediaHeader starts), its bar, without the line above Cast that no
  // onboarding step has, and Cast.
  const ref = await p.eval(
    `const box = (e) => { const b = e.getBoundingClientRect();
      return { l: b.left, r: b.right, t: b.top, b: b.bottom, h: b.height }; };
    const card = document.querySelector('main').firstElementChild;
    const media = box(card.querySelector('[class*="_media_"]'));
    const bar = document.querySelector('[data-sticky-bar]'), bs = getComputedStyle(bar);
    const cast = [...bar.querySelectorAll('button')].find((b) => b.innerText.includes(args.cast));
    return { head: box(document.querySelector('header')), card: box(card),
      cin: { l: media.l, r: media.r },
      bar: { ...box(bar), pt: bs.paddingTop, pb: bs.paddingBottom, bg: bs.backgroundColor,
        h: parseFloat(bs.paddingTop) + box(cast).h + parseFloat(bs.paddingBottom) },
      cast: box(cast) }`,
    { cast: lib.t('start_casting') },
  );
  // The live dot is for sound going out to speakers (§11 call 94): this tab plays, but it is
  // not casting, so its TabCard shows none.
  const tabLive = await p.eval(`const card = document.querySelector('main').firstElementChild;
    return card.querySelectorAll('[class*="_live_"]').length`);
  check('the TabCard shows no live dot while this tab is not casting', tabLive === 0, tabLive);
  const near = (a, b) => Math.abs(a - b) <= 0.5;
  const off = (test) =>
    frames
      .filter((f) => {
        try {
          return !test(f);
        } catch {
          return true;
        }
      })
      .map((f) => f.state);
  const cardOff = off(
    (f) => near(f.card.l, ref.card.l) && near(f.card.r, ref.card.r) && near(f.card.t, ref.card.t),
  );
  check(
    "every onboarding step's Card takes the main popup's card edges and starts where it does",
    cardOff.length === 0,
    { cardOff, ref: ref.card, frames: frames.map((f) => [f.state, f.card]) },
  );
  const edgeOff = frames.flatMap((f) =>
    (f.missing
      ? [{ what: 'no Card', l: NaN, r: NaN }]
      : [{ what: 'card content', l: f.cin.l, r: f.cin.r }, ...f.parts]
    )
      .filter((x) => !near(x.l, ref.cin.l) || !near(x.r, ref.cin.r))
      .map((x) => [f.state, x.what, x.l, x.r]),
  );
  check(
    "every onboarding step's header and body sit on the main popup's content edge",
    edgeOff.length === 0,
    { edgeOff, ref: ref.cin },
  );
  const headOff = off(
    (f) =>
      near(f.head.l, ref.head.l) &&
      near(f.head.r, ref.head.r) &&
      near(f.head.t, ref.head.t) &&
      near(f.head.h, ref.head.h) &&
      near(f.ind, (f.head.l + f.head.r) / 2) &&
      (f.back === null || near(f.back.l, ref.head.l)),
  );
  check(
    "the onboarding's Back and step indicator sit in a row the PopupHeader's size",
    headOff.length === 0 && frames.slice(1).every((f) => f.back !== null),
    { headOff, ref: ref.head, frames: frames.map((f) => [f.state, f.head, f.back, f.ind]) },
  );
  const discOff = off((f) => f.disc === null || Math.abs(f.disc.t - f.title.t) <= 1);
  check(
    "every onboarding step's disc starts with its title, however the title wraps",
    discOff.length === 0,
    { discOff, frames: frames.map((f) => [f.state, f.disc?.t, f.title.t, f.title.h]) },
  );
  const barOff = off(
    (f) =>
      near(f.bar.l, ref.bar.l) &&
      near(f.bar.r, ref.bar.r) &&
      near(f.bar.h, ref.bar.h) &&
      f.bar.pt === ref.bar.pt &&
      f.bar.pb === ref.bar.pb &&
      f.bar.bg === ref.bar.bg &&
      near(f.go.r, ref.cast.r) &&
      near(f.skip.l, ref.cin.l) &&
      // Skip's 4 px focus ring stays inside the bar's edge, clear of the popup's.
      f.skipBox.l - 4 >= ref.bar.l + 0.5,
  );
  check(
    "the onboarding's Skip and Carry on bar has the Cast bar's box and edges, Skip's words on the text edge",
    barOff.length === 0,
    {
      barOff,
      ref: { bar: ref.bar, cast: ref.cast },
      frames: frames.map((f) => [f.state, f.bar, f.go, f.skip]),
    },
  );
  check(
    'the content sits between equal margins',
    shell && Math.abs(m.main.x - shell.x - (shell.right - m.main.right)) < 1,
    { shell, main: m.main },
  );
  check(
    'the shell reserves its gutter on both edges',
    shell?.gutter === 'stable both-edges',
    shell,
  );
  const thin = await p.eval(
    `return getComputedStyle(document.querySelector('[data-scroller] [data-scroller]')).scrollbarWidth`,
  );
  check('scrollbars are thin', thin === 'thin', thin);
  check(
    'the document never scrolls past the popup',
    m.html.overflowY === 'clip' || m.html.sh <= m.html.ch,
    m.html,
  );
  const barSlots = await p.eval(
    `const bar = document.querySelector('[data-sticky-bar]');
    const cast = [...bar.querySelectorAll('button')].find((b) => b.innerText.includes(args.cast));
    const ps = [...bar.querySelectorAll('p')];
    const end = bar.getBoundingClientRect().bottom - parseFloat(getComputedStyle(bar).paddingBottom);
    return { empty: ps.filter((x) => !x.innerText.trim()).length, lines: ps.length,
      gap: Math.round(end - cast.getBoundingClientRect().bottom) }`,
    { cast: lib.t('start_casting') },
  );
  check(
    'the CastBar keeps no empty line under Cast',
    barSlots.empty === 0 && (barSlots.lines > 0 || barSlots.gap === 0),
    barSlots,
  );
  const chosen = await p.eval(`return [...document.querySelectorAll('input[type=checkbox]:checked')]
    .map((c) => c.closest('label')?.innerText.split('\\n')[0].trim())`);
  check('the first choice is a free room alone in its group', chosen.join() === 'Bedroom', chosen);

  // ── A room row takes the octagon on press and on focus, as every pressable does ──
  const rowShape = `const l = [...document.querySelectorAll('label')]
      .find((x) => x.innerText.split('\\n')[0].trim() === 'Living Room');
    const cs = getComputedStyle(l);
    return cs.getPropertyValue('corner-top-left-shape').trim() || 'none';`;
  const row = await p.eval(`const l = [...document.querySelectorAll('label')]
      .find((x) => x.innerText.split('\\n')[0].trim() === 'Living Room');
    l.scrollIntoView({ block: 'nearest' });
    const r = l.getBoundingClientRect();
    return { x: r.x + r.width / 2, y: r.y + r.height / 2 }`);
  const restShape = await p.eval(rowShape);
  await p.mouse('mouseMoved', row.x, row.y);
  await p.mouse('mousePressed', row.x, row.y);
  await lib.sleep(400);
  const pressShape = await p.eval(rowShape);
  await shot(p, '03b-row-pressed');
  // Let go off the row, so the press does not tick it.
  await p.mouse('mouseMoved', 2, 2);
  await p.mouse('mouseReleased', 2, 2);
  await lib.sleep(500);
  const focusShape = await p.eval(`const l = [...document.querySelectorAll('label')]
      .find((x) => x.innerText.split('\\n')[0].trim() === 'Living Room');
    l.querySelector('input').focus({ focusVisible: true });
    await new Promise((r) => setTimeout(r, 400));
    const shape = getComputedStyle(l).getPropertyValue('corner-top-left-shape').trim() || 'none';
    l.querySelector('input').blur();
    return shape`);
  check(
    'a room row rests round and takes the octagon on press and on focus',
    restShape !== pressShape &&
      /superellipse\(0\)|bevel/.test(pressShape) &&
      /superellipse\(0\)|bevel/.test(focusShape),
    { restShape, pressShape, focusShape },
  );
  const stillOff = await p.eval(`return [...document.querySelectorAll('label')]
    .find((x) => x.innerText.split('\\n')[0].trim() === 'Living Room').querySelector('input').checked`);
  check('a press let go off the row does not tick it', stillOff === false, stillOff);

  // ── In a short popup the CastBar's line sits above Cast too ───────────
  // The popup is shorter than its tallest here (no sets yet), so it grows downward, here as
  // far as its tallest.
  // The press let go off the row above left a text selection: clear it for the shots.
  const shortH = await p.eval(`getSelection().removeAllRanges(); return innerHeight`);
  // From the first room to none to another, each frame's Cast top and every line shown: there
  // is always one, so its words change in place and Cast never moves.
  await p.record(
    `const bar = document.querySelector('[data-sticky-bar]');
    const b = [...bar.querySelectorAll('button')].find((x) => x.innerText.includes(args.cast));
    return { y: b.getBoundingClientRect().top, line: bar.querySelector('p')?.innerText ?? '' }`,
    { cast: lib.t('start_casting') },
  );
  await lib.sleep(200);
  for (const room of ['Bedroom', 'Living Room', 'Living Room', 'Bedroom']) {
    await p.clickRoom(room);
    await lib.sleep(200);
  }
  await lib.sleep(500);
  const barSeen = await p.recorded();
  const barLines = changes(barSeen.map((seen) => seen.line));
  const castY = barSeen.map((seen) => seen.y);
  const playsIn = (names) => lib.t('cast_plays_in', { names });
  const chooseOne = lib.t('error_no_speakers_selected');
  check(
    'whatever is chosen there is a line above Cast, and Cast stays put as its words change',
    barLines.join() ===
      [
        playsIn('Bedroom'),
        chooseOne,
        playsIn('Living Room'),
        chooseOne,
        playsIn('Bedroom'),
      ].join() && Math.max(...castY) - Math.min(...castY) <= 0.5,
    { lines: barLines, y: [Math.min(...castY), Math.max(...castY)] },
  );
  await p.clickRoom('Office');
  const shortLine = await until(async () => {
    const spot = await lineSpot(p);
    return spot.line && spot;
  }, 3000);
  await lib.sleep(600);
  await shot(p, '03c-castbar-line-short');
  check(
    'in a short popup the CastBar line sits above Cast',
    shortH < 600 && shortLine?.line && shortLine.above,
    { shortH, shortLine },
  );
  await p.clickRoom('Office');
  await lib.sleep(600);

  // ── Saving a set (one row, one selected) ──────────────────────────────
  await p.clickRoom('Kitchen');
  await p.clickRoom('Study');
  await p.click('button', lib.t('save_set'));
  await lib.sleep(300);
  await p.type('guff');
  await p.key('Enter');
  // Enter saved it; a second submit (Save, if the form were still open) must not add it twice.
  await p.click('form button[type=submit]', lib.t('save')).catch(() => {});
  await lib.sleep(800);
  await shot(p, '04-set-saved');
  const sets = await p.eval(`return [...document.querySelectorAll('button[aria-pressed]')]
    .map((b) => b.innerText.split('\\n')[0].trim() + (b.getAttribute('aria-pressed') === 'true' ? '*' : ''))`);
  check('a new set is listed once', sets.filter((s) => s.startsWith('guff')).length === 1, sets);
  check('exactly one set row is selected', sets.filter((s) => s.endsWith('*')).length === 1, sets);

  // ── The CastBar's line sits above Cast, in every state ────────────────
  // A popup at its tallest grows the bar upward when the line needs a second row, so Cast
  // stays put; a shorter popup grows downward.
  const barNow = () =>
    p.eval(
      `const b = [...document.querySelectorAll('[data-sticky-bar] button')]
      .find((x) => x.innerText.includes(args.cast));
    const s = document.querySelector('[data-scroller]');
    return { y: Math.round(b.getBoundingClientRect().top), h: innerHeight,
      max: s.scrollHeight > s.clientHeight || innerHeight >= 600,
      line: document.querySelector('[data-sticky-bar] p')?.innerText ?? '' }`,
      { cast: lib.t('start_casting') },
    );
  const before = await barNow();
  await p.clickRoom('Office');
  await until(async () => (await barNow()).line.includes('Office'), 3000);
  await lib.sleep(600);
  const withLine = await barNow();
  const shortSpot = await lineSpot(p);
  await shot(p, '04b-castbar-line');
  await p.clickRoom('Office');
  await lib.sleep(600);
  const after = await barNow();
  check(
    'at full height the CastBar line sits above Cast',
    shortSpot.line && shortSpot.above,
    shortSpot,
  );
  check(
    'Cast stays put at full height as the line says more, and comes back as it says less',
    withLine.line.includes('Office') &&
      after.line === before.line &&
      (!before.max || Math.abs(withLine.y - before.y) <= 1) &&
      Math.abs(after.y - before.y) <= 1,
    { before, withLine, after },
  );

  // ── The toolbar icon follows the theme the offscreen document reports ──
  // The offscreen document reports prefers-color-scheme; emulate the other scheme there and
  // then this run's, so the icon is set for both.
  const offscreen = await env.offscreen();
  await offscreen.scheme(!dark);
  const otherIdle = await iconIs(false, !dark);
  await offscreen.scheme(dark);
  const ownIdle = await iconIs(false, dark);
  check(
    "with no cast the toolbar icon is the outline, in each toolbar's ink",
    iconOk(otherIdle, false, !dark) && iconOk(ownIdle, false, dark),
    { otherIdle, ownIdle },
  );

  // ── Casting, then adding a grouped room ───────────────────────────────
  await p.clickRoom('Bedroom');
  await p.clickRoom('Study');
  await p.click('button', lib.t('target_speaker'));
  await until(async () => (await p.text()).includes(lib.t('active_casts')));
  await shot(p, '05-casting');
  const litIcon = await iconIs(true, dark);
  check('while a cast runs the toolbar icon is lit', iconOk(litIcon, true, dark), litIcon);
  await offscreen.scheme(!dark);
  const otherLit = await iconIs(true, !dark);
  await offscreen.scheme(dark);
  const ownLit = await iconIs(true, dark);
  check(
    'a lit toolbar icon follows a change of theme',
    iconOk(otherLit, true, !dark) && iconOk(ownLit, true, dark),
    { otherLit, ownLit },
  );
  const stopInset = await p.eval(`const stop = document.querySelector('button[aria-label^="Stop"]');
    const card = stop.closest('section');
    return Math.round(card.getBoundingClientRect().right - stop.getBoundingClientRect().right)`);
  check('the open tile keeps Stop inside the card, as compact', stopInset >= 12, stopInset);
  const otherBandStop = await stopSpot(p);
  const goHere = await p.eval(
    `return [...document.querySelectorAll('button')]
    .filter((b) => (b.getAttribute('aria-label') || b.innerText).startsWith(args.goToTab)).length`,
    { goToTab: lib.t('go_to_tab') },
  );
  check("on the cast's own tab its tile has no Go to tab", goHere === 0, goHere);
  const bleed = await p.eval(`const band = document.querySelector('section [style*="--art-h"]');
    if (!band) return null;
    const card = band.closest('section'), c = card.getBoundingClientRect(), cs = getComputedStyle(card);
    const b = band.getBoundingClientRect(), edge = parseFloat(cs.borderTopWidth);
    return { start: b.left - c.left - edge, top: b.top - c.top - edge, end: c.right - edge - b.right }`);
  check(
    "the open tile's band bleeds to the card's top and sides",
    bleed !== null && [bleed.start, bleed.top, bleed.end].every((d) => Math.abs(d) < 0.5),
    bleed,
  );

  await p.click('button', lib.t('add_room'));
  await lib.sleep(500);
  const addEdge = await p.eval(
    `const b = [...document.querySelectorAll('button')]
      .find((x) => x.innerText.trim() === args.addRoom);
    const r = b.getBoundingClientRect();
    return document.elementFromPoint(r.left + 1, r.top + r.height / 2)?.closest('button') === b`,
    { addRoom: lib.t('add_room') },
  );
  check('Add a room is whole at its start edge', addEdge === true, addEdge);
  await shot(p, '06-add-mode');
  // With no room ticked the add bar has no line. Each frame's line height from the click on:
  // it must open from 0, not snap to its words.
  await p.record(
    `return document.querySelector('[data-sticky-bar] p')?.getBoundingClientRect().height ?? 0`,
  );
  await p.clickRoom('Office');
  const addSpot = await until(async () => {
    const spot = await lineSpot(p);
    return spot.line && spot;
  }, 3000);
  await lib.sleep(1000);
  await shot(p, '06b-add-mode-line');
  check('in add mode the line sits above Add', addSpot?.line && addSpot.above, addSpot);
  const lineH = await p.recorded();
  const opened = lineH.filter((h) => h > 0);
  const fullH = Math.max(...lineH);
  check(
    'the first line of add mode eases open from 0 rather than snapping',
    lineH[0] === 0 &&
      opened.length >= 4 &&
      opened[0] < fullH / 2 &&
      opened.filter((h) => h < fullH - 0.5).length >= 3,
    { first: opened.slice(0, 8).map((h) => Math.round(h * 10) / 10), fullH },
  );
  await p.click('button', lib.t('add_n_rooms', { count: 1 }));
  const office = await until(async () => {
    const r = (await p.ranges()).find((x) =>
      x.startsWith(lib.t('volume_speaker', { name: 'Office' })),
    );
    return r === `${lib.t('volume_speaker', { name: 'Office' })}=23` && r;
  }, 8000);
  await shot(p, '07-office-joined');
  check(
    'an added room shows its level with no event from it',
    office === `${lib.t('volume_speaker', { name: 'Office' })}=23`,
    await p.ranges(),
  );

  // ── A second tab ──────────────────────────────────────────────────────
  const tab2 = await env.audioTab(await env.ctx.newPage());
  const p2 = await env.popup({ dark });
  await shot(p2, '08-second-tab');
  const goThere = await p2.eval(
    `return [...document.querySelectorAll('button')]
    .filter((b) => (b.getAttribute('aria-label') || b.innerText).startsWith(args.goToTab)).length`,
    { goToTab: lib.t('go_to_tab') },
  );
  check("from another tab, the cast's tile has Go to tab", goThere === 1, goThere);
  // The cast fills the popup; this tab is its card's head, and its rooms wait to be asked for.
  const boxes = async () => ({
    ...(await p2.eval(`const h = document.querySelector('[data-scroller]');
      const rooms = [...document.querySelectorAll('label input[type=checkbox]')];
      const bar = document.querySelector('[data-sticky-bar]');
      const top = (el) => el && Math.round(el.getBoundingClientRect().top);
      return { rooms: rooms.length, overflow: h.scrollHeight - h.clientHeight,
        barTop: top(bar), cardTop: top(document.getElementById('this-tab')),
        firstRoom: top(rooms[0]) }`)),
    bar: (await barOf(p2)).map((button) => button.name),
  });
  const waiting = await boxes();
  check(
    'with another tab casting, this tab shows no rooms and the popup does not scroll',
    waiting.rooms === 0 && waiting.overflow <= 1 && waiting.bar.join() === lib.t('cast_this_tab'),
    waiting,
  );
  await p2.castThisTab();
  const askedFocus = await focusOn(p2, 'H2', 'Test tone');
  await lib.sleep(500);
  const asked = await boxes();
  await shot(p2, '08a-second-tab-rooms');
  check(
    "Cast this tab shows its rooms in view, and focus moves to the tab's title",
    asked.rooms === 6 &&
      asked.bar[0] === lib.t('cancel') &&
      asked.cardTop >= 0 &&
      asked.firstRoom < asked.barTop &&
      Boolean(askedFocus),
    { asked, askedFocus },
  );
  const tickedByDefault = (await pickerRows(p2)).filter((r) => r.checked).map((r) => r.name);
  await p2.click('[data-sticky-bar] button', lib.t('cancel'));
  const backFocus = await focusOn(p2, 'BUTTON', lib.t('cast_this_tab'));
  const putAway = await boxes();
  check(
    'Cancel puts the rooms away, and focus comes back to Cast this tab',
    putAway.rooms === 0 && Boolean(backFocus),
    { putAway, backFocus },
  );
  // A double-click: its second click lands on whatever the first one put under the pointer.
  const doubleClick = async (name) => {
    const at = await p2.eval(
      `${BAR} const r = buttons.find((b) => nameOf(b) === args.name).getBoundingClientRect();
      return { x: r.x + r.width / 2, y: r.y + r.height / 2 };`,
      { name },
    );
    await p2.clickAt(at);
    await p2.clickAt(at, 2);
    await lib.sleep(300);
    const under = await p2.eval(
      `const el = document.elementFromPoint(args.x, args.y);
      return el?.closest('button, label')?.innerText ?? el?.tagName`,
      at,
    );
    const ticked = (await pickerRows(p2)).filter((r) => r.checked).map((r) => r.name);
    return { under, ticked, bar: await barOf(p2) };
  };
  const doubled = await doubleClick(lib.t('cast_this_tab'));
  check(
    'a double-click on Cast this tab shows the rooms, ticks none and starts nothing',
    doubled.bar.length === 2 &&
      doubled.bar.every((b) => !b.busy && !b.off) &&
      doubled.ticked.join() === tickedByDefault.join(),
    { doubled, tickedByDefault },
  );
  // The second click on Cast itself, as in a popup already at its full height.
  await p2.click('[data-sticky-bar] button', lib.t('cancel'));
  await p2.castThisTab();
  await p2.click('[data-sticky-bar] button', lib.t('target_speaker'), 2);
  const onCast = (await barOf(p2)).at(-1);
  check('nor does its second click on Cast start one', !onCast.busy && !onCast.off, onCast);
  const doubledBack = await doubleClick(lib.t('cancel'));
  check(
    'a double-click on Cancel puts the rooms away, and leaves them away',
    doubledBack.bar.map((b) => b.name).join() === lib.t('cast_this_tab'),
    doubledBack,
  );
  await p2.castThisTab();
  const chosen2 =
    await p2.eval(`return [...document.querySelectorAll('input[type=checkbox]:checked')]
    .map((c) => c.closest('label')?.innerText.split('\\n')[0].trim())`);
  check(
    'a second tab does not preselect rooms another cast holds',
    !chosen2.includes('Kitchen') && !chosen2.includes('Office'),
    chosen2,
  );
  // With a cast running (the popup at its tallest), a choice's line still sits above Cast.
  const castBefore = await p2.eval(
    `return Math.round([...document.querySelectorAll('[data-sticky-bar] button')]
    .find((x) => x.innerText.includes(args.cast)).getBoundingClientRect().top)`,
    { cast: lib.t('start_casting') },
  );
  await p2.clickRoom('Bathroom');
  const tabSpot = await until(async () => {
    const spot = await lineSpot(p2);
    return spot.line && spot;
  }, 3000);
  await lib.sleep(600);
  await shot(p2, '08b-second-tab-line');
  const castAfter = await p2.eval(
    `return Math.round([...document.querySelectorAll('[data-sticky-bar] button')]
    .find((x) => x.innerText.includes(args.cast)).getBoundingClientRect().top)`,
    { cast: lib.t('start_casting') },
  );
  check(
    'with a cast running, the line sits above Cast and Cast stays put',
    tabSpot?.line && tabSpot.above && Math.abs(castAfter - castBefore) <= 1,
    { tabSpot, castBefore, castAfter },
  );
  // A room of the cast says which cast holds it, and the line says it leaves that cast: the
  // cast plays on in the rooms it keeps, and its Sonos group is its own affair.
  await chooseRooms(p2, ['Kitchen']);
  await lib.sleep(700);
  const taking = {
    row: (await pickerRows(p2)).find((row) => row.name === 'Kitchen').text,
    line: await p2.eval(`return document.querySelector('[data-sticky-bar] p')?.innerText`),
  };
  await shot(p2, '08c-second-tab-takes');
  check(
    'a room another tab casts to names that cast, and the line says it leaves it',
    taking.row.includes('Test tone') &&
      taking.line === lib.t('hint_replace_cast', { count: 1, names: 'Kitchen' }),
    taking,
  );
  await p2.click('[data-sticky-bar] button', lib.t('cancel'));
  await p2.castThisTab();
  const afresh = await pickerRows(p2);
  check(
    'asked for again, the rooms are chosen afresh: never one another cast holds',
    afresh.length === 6 && !afresh.find((row) => row.name === 'Kitchen').checked,
    afresh,
  );
  problems.push(...p2.problems);
  p2.close();
  // Go to tab from another window brings the cast's window forward, not only its tab.
  await env.sw.evaluate(async () => {
    const [here] = await chrome.tabs.query({ active: true, lastFocusedWindow: true });
    await chrome.windows.create({ tabId: here.id, focused: true });
  });
  await lib.sleep(800);
  const lastWindow = () => env.sw.evaluate(async () => (await chrome.windows.getLastFocused()).id);
  const away = await lastWindow();
  const pw = await env.popup({ dark });
  await pw.click('button', lib.t('go_to_tab')).catch(() => {});
  const home = await until(async () => {
    const now = await lastWindow();
    return now !== away && now;
  }, 3000);
  check('Go to tab brings a tab in another window forward, window and all', Boolean(home), {
    away,
    home,
  });
  pw.close();
  await tab2.close();
  await tab.bringToFront();

  // ── A speaker drops off the network, and is removed ───────────────────
  p = await env.popup({ dark });
  await lib.control('/vanish?room=Office');
  const gone = await until(async () => {
    const text = await p.text();
    return (
      text.includes(lib.t('speaker_lead_not_answering', { name: 'Office' })) &&
      text.includes(lib.t('badge_not_answering'))
    );
  }, 8000);
  await shot(p, '09-office-gone');
  check('a speaker gone from the household is said on its cast', gone === true, await p.text());

  if (await p.eval(`return document.querySelector('details')?.open === false`)) {
    await p.click('summary', '2 rooms');
    await lib.sleep(400);
  }
  await p.click('button[aria-label^="Remove Office"]');
  const barBg = await until(() =>
    p.eval(`const bar = document.querySelector('[data-sticky-bar]');
      return bar && [getComputedStyle(bar).backgroundColor, getComputedStyle(document.body).backgroundColor]`),
  );
  await shot(p, '10-undo-toast');
  check('a Toast with no bar sits on the ground', barBg && barBg[0] === barBg[1], barBg);

  await p.click('button[aria-label^="Stop"]');
  await lib.sleep(1500);
  const outIcon = await iconIs(false, dark);
  check('once the cast stops the toolbar icon goes out', iconOk(outIcon, false, dark), outIcon);
  problems.push(...p.problems);
  offscreen.close();
  p.close();

  // ── Joining rows line up with the room playing alone ──────────────────
  // One room plays, without Remove (Stop ends it); two are added and answer slowly, so they
  // stay Joining…. Every row's Slider must start and end at one place.
  p = await env.popup({ dark });
  const ticked = await p.eval(`return [...document.querySelectorAll('input[type=checkbox]:checked')]
    .map((c) => c.closest('label').innerText.split('\\n')[0].trim())`);
  for (const name of ticked) await p.clickRoom(name);
  await p.clickRoom('Living Room');
  await p.click('button', lib.t('target_speaker'));
  await until(async () => (await p.text()).includes(lib.t('active_casts')));
  // A cast's only room keeps no empty Remove slot (§11 call 94): checked against the master
  // below, which runs the card's full width.
  const lone = await until(async () => {
    const rows = await rowColumns(p);
    return rows.length === 1 && rows[0];
  });
  await shot(p, '09a-one-room');
  await p.click('button', lib.t('add_room'));
  await lib.sleep(500);
  await p.clickRoom('Kitchen');
  await p.clickRoom('Study');
  await lib.control('/slow?room=Kitchen&action=SetAVTransportURI&ms=6000');
  await lib.control('/slow?room=Study&action=SetAVTransportURI&ms=6000');
  await p.click('button', lib.t('add_n_rooms', { count: 2 }));
  const joiningRows = await until(async () => {
    await p.eval(`const d = document.querySelector('details');
      if (d && !d.open) d.querySelector('summary').click()`);
    const rows = await rowColumns(p);
    return (
      rows.filter((r) => r.busy).length === 2 && rows.some((r) => !r.busy && !r.remove) && rows
    );
  }, 5000);
  await lib.sleep(400);
  await shot(p, '09b-joining-rows');
  check(
    "every cast row's slider starts and ends at one place, joining or alone without Remove",
    lined(joiningRows),
    joiningRows,
  );
  await lib.control('/slow?room=Kitchen&action=SetAVTransportURI&ms=0');
  await lib.control('/slow?room=Study&action=SetAVTransportURI&ms=0');
  const joinedRows = await until(async () => {
    const rows = await rowColumns(p);
    return rows.length === 3 && rows.every((r) => !r.busy && r.remove) && rows;
  }, 12000);
  check(
    'once joined, with Remove on every row, the sliders still line up',
    lined(joinedRows),
    joinedRows,
  );
  // The master above the fold runs the card's full width (§11 call 94): it starts where the
  // rooms' sliders do and ends past them, as it has no Remove slot to keep.
  const masterCol = await p.eval(`const row = document.querySelector('[role=group][aria-label]');
    const card = row?.closest('section, article, [class*="_card_"]');
    const m = card && [...card.querySelectorAll('input[type=range]')]
      .find((i) => !i.closest('[role=group][aria-label]'));
    const r = m?.getBoundingClientRect();
    return r ? { l: r.left, r: r.right } : null`);
  const firstRow = Array.isArray(joinedRows) ? joinedRows[0] : null;
  check(
    "the master's slider starts where the rooms' do and runs past their end, the full width",
    masterCol !== null &&
      firstRow !== null &&
      Math.abs(masterCol.l - firstRow.l) <= 0.5 &&
      masterCol.r - firstRow.r >= 24,
    { masterCol, row: firstRow },
  );
  check(
    "a cast's only room has its slider run the full width, as the master's does",
    Boolean(lone) &&
      masterCol !== null &&
      firstRow !== null &&
      Math.abs(lone.l - firstRow.l) <= 0.5 &&
      Math.abs(lone.r - masterCol.r) <= 0.5,
    { lone, masterCol, row: firstRow },
  );
  await p.click('button[aria-label^="Stop"]');
  await lib.sleep(1500);
  problems.push(...p.problems);
  p.close();

  // ── One room on a red band: Stop stays in the head row ────────────────
  // A red artwork sets the red guard. Stop once moved under the band, onto its own line, so
  // a one-room cast of "Titanium" had it there and a two-room cast beside the title (§11
  // call 94). It sits at one spot on every band.
  await env.audioTab(tab, '?red');
  p = await env.popup({ dark });
  for (const name of await p.eval(`return [...document.querySelectorAll('input[type=checkbox]:checked')]
    .map((c) => c.closest('label').innerText.split('\\n')[0].trim())`))
    await p.clickRoom(name);
  await p.clickRoom('Living Room');
  await p.click('button', lib.t('target_speaker'));
  const redStop = await until(async () => {
    const spot = (await p.text()).includes(lib.t('active_casts')) && (await stopSpot(p));
    return spot?.red && spot;
  }, 8000);
  await lib.sleep(400);
  await shot(p, '09c-one-room-red-band');
  check(
    'on a red band Stop stays in the head row, at the spot it has on another band',
    Boolean(redStop?.red && redStop.row && redStop.onBand) &&
      otherBandStop !== null &&
      redStop.top === otherBandStop.top &&
      redStop.end === otherBandStop.end,
    { redStop, otherBandStop },
  );

  // ── A new track's band fades to its colour (§11 call 99) ──────────────
  // The owner saw the band jump when the artwork changed. The page plays a new track with the
  // teal artwork; the band, sampled every frame, must pass through colours that are neither end
  // over about --dur-change, never moving most of the way in one frame.
  await p.eval(`const probe = document.createElement('canvas').getContext('2d', { willReadFrequently: true });
    const rgba = (c) => { probe.clearRect(0, 0, 1, 1); probe.fillStyle = c; probe.fillRect(0, 0, 1, 1);
      return [...probe.getImageData(0, 0, 1, 1).data]; };
    const band = document.querySelector('section [style*="--art-h"]');
    const title = band.querySelector('[id$="-title"]');
    window.__band = { frames: [], done: false };
    const t0 = performance.now();
    const tick = () => {
      const t = performance.now() - t0;
      window.__band.frames.push({ t, bg: rgba(getComputedStyle(band).backgroundColor),
        ink: rgba(getComputedStyle(title).color) });
      if (t < 5000) requestAnimationFrame(tick); else window.__band.done = true;
    };
    requestAnimationFrame(tick);
    return true`);
  await lib.sleep(300);
  await tab.evaluate(() => {
    navigator.mediaSession.metadata = new MediaMetadata({
      title: 'Test tone',
      artist: 'Real-extension rig',
      artwork: [{ src: location.origin + '/art.png', sizes: '96x96', type: 'image/png' }],
    });
  });
  await until(() => p.eval('return window.__band.done'), 8000);
  const fade = await p.eval(`const f = window.__band.frames;
    const apart = (a, b) => Math.max(...a.map((v, i) => Math.abs(v - b[i])));
    const first = f[0], last = f.at(-1);
    const moved = f.filter((x) => apart(x.bg, first.bg) > 1 && apart(x.bg, last.bg) > 1);
    const steps = f.slice(1).map((x, i) => apart(x.bg, f[i].bg));
    const dur = getComputedStyle(document.documentElement).getPropertyValue('--dur-change').trim();
    return { span: apart(first.bg, last.bg), between: moved.length,
      took: moved.length ? Math.round(moved.at(-1).t - moved[0].t) : 0,
      maxStep: Math.max(...steps), inkMoved: f.some((x) => apart(x.ink, first.ink) > 1 && apart(x.ink, last.ink) > 1),
      dur, title: document.querySelector('section [id$="-title"]').textContent }`);
  await shot(p, '09d-band-after-track-change');
  check(
    "a new track's band fades to its colour, the title's ink with it, over --dur-change",
    fade?.title === 'Test tone' &&
      fade.span > 20 &&
      fade.between >= 4 &&
      fade.took >= 100 &&
      fade.took <= 450 &&
      fade.maxStep < fade.span * 0.6 &&
      fade.inkMoved,
    fade,
  );
  await p.click('button[aria-label^="Stop"]');
  await lib.sleep(1500);
  problems.push(...p.problems);
  p.close();
  await env.audioTab(tab);

  // ── Every room in one cast: nothing left to add ───────────────────────
  p = await env.popup({ dark });
  // Every room the household has now (Office dropped off the network above).
  const everywhere = await p.eval(
    `return [...document.querySelectorAll('button')]
    .find((b) => b.innerText.startsWith(args.everywhere)).innerText.match(/(\\d+) rooms/)[0]`,
    { everywhere: lib.t('everywhere') },
  );
  await p.click('button', lib.t('everywhere'));
  // The line comes in above Cast and moves it down in a short popup: let it settle.
  await lib.sleep(600);
  await p.click('button', lib.t('target_speaker'));
  await until(
    async () => (await p.text()).includes(`Casting now`) && (await p.text()).includes(everywhere),
    10000,
  );
  const addButtons = () =>
    p.eval(
      `return [...document.querySelectorAll('button')]
      .filter((b) => b.innerText.trim() === args.addRoom).length`,
      { addRoom: lib.t('add_room') },
    );
  await shot(p, '10b-everywhere');
  check('a cast in every room offers no Add a room', (await addButtons()) === 0, await p.text());
  if (await p.eval(`return document.querySelector('details')?.open === false`)) {
    await p.click('summary', everywhere);
    await lib.sleep(400);
  }
  await p.click('button[aria-label^="Remove Study"]');
  const back = await until(async () => (await addButtons()) === 1, 6000);
  check('a room leaving it brings Add a room back', back === true, await p.text());
  await p.click('button', lib.t('add_room'));
  await lib.sleep(500);
  await p.clickRoom('Study');
  await p.click('button', lib.t('add_n_rooms', { count: 1 }));
  const shut = await until(
    async () =>
      (await addButtons()) === 0 &&
      !(await barOf(p)).some((button) => button.name === lib.t('cancel')) &&
      (await p.text()).includes(everywhere),
    8000,
  );
  await shot(p, '10c-everywhere-again');
  check('adding the last room shuts add mode and Add a room goes', shut === true, await p.text());
  await p.click('button[aria-label^="Stop"]');
  await lib.sleep(1500);
  problems.push(...p.problems);
  p.close();

  // ── Settings while a cast plays: the next-cast Notice (DESIGN.md §11 call 103) ──
  // Bespoke PCM first, so Smoothing is on the page, then a cast. The Notice shows only while
  // a setting that reaches the cast differs from what it started with: Smoothing or Keep the tab
  // awake changed brings it, changed back takes it away, Theme never brings it, a reload mid-cast
  // keeps it, and the cast stopping takes it away.
  const nc = await env.options();
  await nc.scheme(dark);
  const ncPage = env.ctx.pages().find((x) => x.url().includes('/src/options/'));
  // A probe during a reload finds no context; it counts as not ready yet.
  const ncReady = () =>
    until(() =>
      nc
        .eval(`return !!document.querySelector('input[name=audioMode]:checked')`)
        .catch(() => false),
    );
  await ncReady();
  const nextCastShown = () =>
    nc.eval(
      `return [...document.querySelectorAll('[data-notice]')].some((n) =>
        args.texts.some((t) => n.innerText.includes(t)))`,
      { texts: [lib.t('next_cast_notice', { count: 1 }), lib.t('next_cast_notice', { count: 2 })] },
    );
  const selectValue = (id) =>
    nc.eval(
      `const s = document.getElementById(args.id);
      return s ? { value: s.value, options: [...s.options].map((o) => o.value) } : null`,
      { id },
    );
  const choose = async (id, value) => {
    await nc.eval(
      `const s = document.getElementById(args.id);
      s.value = args.value;
      s.dispatchEvent(new Event('change', { bubbles: true }));`,
      { id, value },
    );
    await lib.sleep(600);
  };
  const modeBefore = await nc.eval(
    `return document.querySelector('input[name=audioMode]:checked').closest('label').innerText.split('\\n')[0]`,
  );
  await nc.click('label', lib.t('audio_mode_custom'));
  await lib.sleep(600);
  const codecBefore = (await selectValue('audio-codec'))?.value;
  await choose('audio-codec', 'pcm');
  if (await nc.eval(`return document.querySelector('details')?.open === false`)) {
    await nc.click('summary', lib.t('audio_advanced'));
    await lib.sleep(400);
  }
  const smoothing = await selectValue('audio-smoothing');
  check('the next-cast pass has Smoothing to change', Boolean(smoothing), smoothing);
  check('no next-cast Notice without a cast', (await nextCastShown()) === false);

  await tab.bringToFront();
  const pc = await env.popup({ dark });
  await pc.clickRoom('Kitchen');
  await pc.click('button', lib.t('target_speaker'));
  const ncCasting = await until(
    async () => (await pc.text()).includes(lib.t('active_casts')),
    8000,
  );
  check('the next-cast pass starts a cast', Boolean(ncCasting), await pc.text());
  problems.push(...pc.problems);
  pc.close();
  await ncPage?.bringToFront();
  await lib.sleep(1000);
  check('no next-cast Notice while the settings match the cast', (await nextCastShown()) === false);

  const otherSmoothing = smoothing?.options.find((v) => v !== smoothing.value);
  await choose('audio-smoothing', otherSmoothing);
  const ncShown = await until(nextCastShown, 3000);
  check('changing Smoothing mid-cast shows the next-cast Notice', ncShown === true);
  await shot(nc, '10d-next-cast-smoothing');

  await choose('audio-smoothing', smoothing?.value);
  const ncGone = await until(async () => (await nextCastShown()) === false, 3000);
  check('changing Smoothing back takes the next-cast Notice away', ncGone === true);

  // A setting far down the page, which is no part of the encoder config. The Notice is at the
  // window's end, so both are in view; a picture of it in each scheme, for review.
  const awake = lib.t('keep_tab_audible_enable');
  // Pressed at the window's end, where the bar would cover it.
  await clickSwitch(nc, awake, 'end');
  const ncBothInView = () =>
    nc.eval(
      `const notice = document.querySelector('[data-sticky-bar] [data-notice]');
      const setting = document.activeElement.closest('label, [data-setrow]');
      const [said, words] = [notice, setting].map((el) => el?.getBoundingClientRect());
      return Boolean(said) && said.bottom <= innerHeight && words.top >= 0 && words.bottom <= said.top`,
    );
  check(
    'changing Keep the tab awake mid-cast shows it, in view together with the setting',
    (await until(ncBothInView, 3000)) === true,
  );
  for (const scheme of [!dark, dark]) {
    await nc.scheme(scheme);
    await lib.sleep(400);
    await shot(nc, `10d-next-cast-awake-${scheme ? 'dark' : 'light'}`);
  }
  await clickSwitch(nc, awake);
  check(
    'changing it back takes the Notice away',
    (await until(async () => (await nextCastShown()) === false, 3000)) === true,
  );

  // A choice is a row of words round its radio, and all of it stays in view. Bespoke in mono is
  // what differs from the cast; Luxurious is what it plays. In a short window, as Quality is too
  // near the page's start to reach the end of a tall one.
  await choose('audio-channels', '1');
  await nc.click('label', lib.t('audio_mode_high'));
  await until(async () => (await nextCastShown()) === false, 3000);
  await resize(nc, 1200, scale, 480);
  const bespoke = lib.t('audio_mode_custom');
  const ncEnd = await nc.eval(
    `const option = [...document.querySelectorAll('label')].find((l) => l.innerText.includes(args.bespoke));
    option.scrollIntoView({ block: 'end', behavior: 'instant' });
    return Math.round(innerHeight - option.getBoundingClientRect().bottom)`,
    { bespoke },
  );
  await nc.click('label', bespoke);
  check(
    'changing Quality at the window end shows it, in view together with the whole choice',
    ncEnd < 40 && (await until(ncBothInView, 3000)) === true,
    { ncEnd },
  );
  await shot(nc, '10d-next-cast-quality');
  await choose('audio-channels', '2');
  await until(async () => (await nextCastShown()) === false, 3000);
  await nc.cdp.send('Emulation.clearDeviceMetricsOverride');
  await lib.sleep(300);

  await nc.click('[role="radiogroup"] label', lib.t('appearance_theme_light'));
  await lib.sleep(800);
  check('changing Theme mid-cast shows no next-cast Notice', (await nextCastShown()) === false);
  await nc.click('[role="radiogroup"] label', lib.t('appearance_theme_auto'));
  await lib.sleep(400);

  // Theme was the control used last; the page is then scrolled away from it.
  const ncAt = await nc.eval(
    `scrollTo({ top: document.documentElement.scrollHeight, behavior: 'instant' });
    return scrollY`,
  );
  await lib.sleep(300);
  await store(nc, { keepTabAudible: false });
  const ncUnasked = await until(nextCastShown, 3000);
  await lib.sleep(600);
  const ncStill = await nc.eval('return scrollY');
  check(
    'a next-cast Notice that comes by itself leaves the page where it is',
    ncUnasked === true && ncAt > 0 && ncStill === ncAt,
    { ncUnasked, ncAt, ncStill },
  );
  await store(nc, { keepTabAudible: true });
  await until(async () => (await nextCastShown()) === false, 3000);

  await choose('audio-smoothing', otherSmoothing);
  // Reloaded through CDP: a reload from inside the page drops the context its call runs in.
  await nc.cdp.send('Page.reload');
  await lib.sleep(1200);
  await ncReady();
  const ncReloaded = await until(nextCastShown, 4000);
  check('an options page opened mid-cast still shows the next-cast Notice', ncReloaded === true);

  // Stopped as the popup's Stop stops it: one STOP_CAST per running cast.
  await nc.eval(`const { casts } = await chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' });
    for (const c of casts) await chrome.runtime.sendMessage({ type: 'STOP_CAST', payload: { tabId: c.tabId } });`);
  const ncStopped = await until(async () => (await nextCastShown()) === false, 4000);
  check('the cast stopping takes the next-cast Notice away', ncStopped === true);

  // Back as the rest of the walk expects it.
  await choose('audio-smoothing', smoothing?.value);
  if (codecBefore) await choose('audio-codec', codecBefore);
  await nc.click('label', modeBefore);
  await lib.sleep(600);
  problems.push(...nc.problems);
  nc.close();
  await ncPage?.close();
  await tab.bringToFront();

  // ── Settings › Saved sets: rename, remove at once, Undo ───────────────
  const o = await env.options();
  await o.scheme(dark);
  const optionsPage = env.ctx.pages().find((x) => x.url().includes('/src/options/'));
  await optionsPage?.bringToFront();
  const setsText = () =>
    o.eval(
      `return [...document.querySelectorAll('section')]
      .find((s) => s.innerText.startsWith(args.sets))?.innerText ?? ''`,
      { sets: lib.t('sets_section_title') },
    );
  const listed = await until(async () => (await setsText()).includes('guff') && (await setsText()));
  check(
    'Settings lists the saved set with its room count',
    /guff\n\d rooms/.test(listed || ''),
    listed,
  );
  await o.click('button[aria-label="Rename guff"]');
  const editing = await until(
    () => o.eval(`return document.activeElement?.tagName === 'INPUT'`),
    3000,
  );
  check(
    'Rename opens the name field in place, with focus in it',
    editing === true,
    await setsText(),
  );
  // The name is selected, so typing replaces it; an empty name is refused first.
  await o.key('Backspace');
  await o.key('Enter');
  await lib.sleep(400);
  const refused = await setsText();
  check(
    'an empty set name is refused in place',
    refused.includes(lib.t('set_name_required')),
    refused,
  );
  await o.type('Upstairs');
  await o.key('Enter');
  await lib.sleep(600);
  const renamed = await o.eval(`return document.activeElement.getAttribute('aria-label')`);
  check(
    'a renamed set keeps its row, and focus goes back to its Rename',
    /Upstairs\n\d rooms/.test(await setsText()) &&
      renamed === lib.t('set_rename_named', { name: 'Upstairs' }),
    { text: await setsText(), focus: renamed },
  );
  await o.click('button[aria-label="Remove Upstairs"]');
  const toast = await until(async () => {
    const text = await o.text();
    return (
      text.includes(lib.t('set_removed', { name: 'Upstairs' })) &&
      text.includes(lib.t('undo')) &&
      text
    );
  });
  await o.eval(
    `[...document.querySelectorAll('section')]
    .find((s) => s.innerText.startsWith(args.sets))
    ?.scrollIntoView({ block: 'center', behavior: 'instant' })`,
    { sets: lib.t('sets_section_title') },
  );
  await shot(o, '10d-sets-removed');
  check(
    'Remove takes the set out at once and the Toast offers Undo',
    Boolean(toast) && (await setsText()).includes(lib.t('sets_empty_title')),
    await o.text(),
  );
  await o.click('button', lib.t('undo'));
  const undone = await until(async () => /Upstairs\n\d rooms/.test(await setsText()));
  check(
    'Undo puts the set back, and the Toast goes',
    undone === true &&
      (await o.eval(`return document.querySelector('[data-sticky-bar]').innerText.trim() === ''`)),
    await o.text(),
  );

  // Escape cancels Rename, and focus goes back to Rename.
  await o.click('button[aria-label="Rename Upstairs"]');
  await until(() => o.eval(`return document.activeElement?.tagName === 'INPUT'`), 3000);
  await o.key('Escape');
  await lib.sleep(400);
  const escaped =
    await o.eval(`return { input: !!document.querySelector('section input[type=text], section input:not([type])'),
    focus: document.activeElement.getAttribute('aria-label') }`);
  check(
    'Escape cancels Rename, and focus goes back to Rename',
    escaped.focus === lib.t('set_rename_named', { name: 'Upstairs' }) &&
      !(await setsText()).includes(lib.t('name_set')),
    escaped,
  );

  // A long name wraps in place: Rename and Remove stay beside it, as on a short one.
  const longName = 'Downstairs with a much longer name than anyone would type';
  await o.click('button[aria-label="Rename Upstairs"]');
  await until(() => o.eval(`return document.activeElement?.tagName === 'INPUT'`), 3000);
  await o.type(longName);
  await o.key('Enter');
  await until(async () => (await setsText()).includes(longName), 3000);
  const longRow = await o.eval(
    `const btn = [...document.querySelectorAll('button[aria-label]')].find(
      (b) => b.getAttribute('aria-label') === args.removeLabel);
    const row = btn.closest('li'), name = row.querySelector('span span');
    const b = btn.getBoundingClientRect(), t = name.getBoundingClientRect(), r = row.getBoundingClientRect();
    return { beside: b.top < t.bottom, inside: t.right <= r.right + 0.5, rowW: Math.round(r.width) }`,
    { removeLabel: lib.t('set_remove_named', { name: longName }) },
  );
  await shot(o, '10e-sets-long-name');
  check(
    'a long set name wraps beside Rename and Remove in Settings',
    longRow.beside && longRow.inside,
    longRow,
  );
  problems.push(...o.problems);
  o.close();
  await optionsPage?.close();
  await tab.bringToFront();

  // The same name in the popup wraps in its row and never widens the popup.
  p = await env.popup({ dark });
  await until(() => p.eval(`return !!document.querySelector('button[aria-pressed]')`), 4000);
  const wide = await p.eval(`const s = document.querySelector('[data-scroller]');
    const row = [...document.querySelectorAll('button[aria-pressed]')]
      .find((b) => b.innerText.includes('Downstairs'));
    row?.scrollIntoView({ block: 'nearest' });
    const card = row?.getBoundingClientRect();
    return { sw: s.scrollWidth, cw: s.clientWidth, row: !!row,
      inside: card ? card.right <= s.getBoundingClientRect().right : null }`);
  await shot(p, '10f-popup-long-set');
  check(
    'a long set name never widens the popup',
    wide.row && wide.sw <= wide.cw && wide.inside,
    wide,
  );
  problems.push(...p.problems);
  p.close();

  // ── Focus after Cast and Stop (P-stop), by every focusin on the way there ──
  /**
   * Presses a button from the keyboard, with a clean record of where focus goes next.
   * @param {import('./lib.mjs').Target} page - The popup
   * @param {string} start - How the button's name starts
   * @param {string} [tile] - Words its cast's tile must hold
   */
  const keyPress = async (page, start, tile = '') => {
    await page.eval(
      `const b = [...document.querySelectorAll('button')].find((x) =>
        (x.getAttribute('aria-label') || x.innerText).trim().startsWith(args.start) &&
        (!args.tile || x.closest('[id^="cast-"]')?.innerText.includes(args.tile)));
      b.scrollIntoView({ block: 'nearest', behavior: 'instant' });
      b.focus({ focusVisible: true });
      window.focusTrail = [];
      if (!window.focusTrailOn) {
        window.focusTrailOn = true;
        document.addEventListener('focusin', (e) => window.focusTrail.push(
          e.target.tagName + ':' + (e.target.getAttribute('aria-label') || e.target.innerText).trim()));
      }`,
      { start, tile },
    );
    await page.key('Enter');
  };
  /**
   * Chooses one room, unticking what the popup chose for itself (the last cast's rooms), then
   * waits for Cast to name it.
   * @param {import('./lib.mjs').Target} page - The popup
   * @param {string} room - The room
   */
  const chooseOnly = async (page, room) => {
    const ready = await until(() =>
      page.eval(`return document.querySelectorAll('label input[type=checkbox]').length > 0`),
    );
    if (!ready) throw new Error('the popup shows no rooms');
    await page.eval(
      `for (const label of document.querySelectorAll('label')) {
        const box = label.querySelector('input[type=checkbox]');
        const want = label.innerText.split('\\n')[0].trim() === args.room;
        if (box && box.checked !== want) box.click();
      }`,
      { room },
    );
    const named = await until(() =>
      page.eval(
        `return [...document.querySelectorAll('button')].some((b) =>
        b.innerText.trim() === args.castOne && b.getAttribute('aria-disabled') !== 'true')`,
        { castOne: lib.t('cast_to_n_rooms', { count: 1 }) },
      ),
    );
    if (!named)
      throw new Error('Cast does not name one room: ' + (await page.text()).slice(0, 200));
  };

  p = await env.popup({ dark });
  await chooseOnly(p, 'Bedroom');
  await p.click('button', lib.t('target_speaker'));
  const mouseCast = await focusOn(p, 'H3', 'Test tone');
  check(
    "after a click on Cast focus is on the cast's title, with no ring",
    mouseCast && !mouseCast.visible,
    mouseCast ?? (await focusNow(p)),
  );
  await shot(p, '11a-focus-after-mouse-cast');
  await keyPress(p, lib.lead('stop_cast_named'));
  const lastStop = await focusOn(p, 'H2', '');
  check(
    "Stop on the only cast moves focus straight to the TabCard's heading",
    lastStop?.trail.length === 1,
    lastStop ?? (await focusNow(p)),
  );
  await until(async () => !(await p.text()).includes(lib.t('active_casts')));

  await chooseOnly(p, 'Bedroom');
  await keyPress(p, lib.t('target_speaker'));
  const keyCast = await focusOn(p, 'H3', 'Test tone');
  check(
    "Cast from the keyboard moves focus straight to the cast's title, and shows it",
    keyCast?.visible && keyCast.trail.length === 1,
    keyCast ?? (await focusNow(p)),
  );
  await shot(p, '11b-focus-after-key-cast');
  // A second press of Cast lands on the title, not on a Stop with no Undo.
  await p.key('Enter');
  await lib.sleep(1000);
  const afterSecond = await p.eval(`return chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' })
    .then((r) => r.casts.length)`);
  check(
    'a second press of Enter after Cast leaves the cast running',
    afterSecond === 1,
    afterSecond,
  );

  const focusTab = await env.audioTab(await env.ctx.newPage());
  const pf = await env.popup({ dark });
  await pf.castThisTab();
  await chooseOnly(pf, 'Kitchen');
  await keyPress(pf, lib.t('target_speaker'));
  const secondCast = await until(async () => {
    const now = await focusNow(pf);
    return now.expanded !== null && now.tile.includes('Kitchen') ? now : null;
  }, 8000);
  check(
    "a second cast's Cast moves focus to its own disclosure, never into the other cast",
    secondCast?.trail.length === 1,
    secondCast ?? (await focusNow(pf)),
  );
  /**
   * Makes the worker's sends of one kind to the offscreen document wait, fail, or both.
   * @param {string} type - The message
   * @param {object} how - What it does
   * @param {boolean} [how.wait] - Held until letGo()
   * @param {string} [how.error] - Answered with this failure, and never sent
   * @returns {Promise<void>} Resolves once in place
   */
  const sendDoes = (type, how) =>
    env.sw.evaluate(
      ({ type, wait, error }) => {
        globalThis.__realSend ??= chrome.runtime.sendMessage;
        const send = globalThis.__realSend;
        const gate = new Promise((resolve) => {
          globalThis.__letGo = resolve;
        });
        chrome.runtime.sendMessage = async (m, ...rest) => {
          if (m?.type === type) {
            if (wait) await gate;
            if (error) return { success: false, error };
          }
          return send.call(chrome.runtime, m, ...rest);
        };
      },
      { type, ...how },
    );
  /**
   * Lets a held send go on, and later ones through.
   * @returns {Promise<void>} Resolves once done
   */
  const letGo = () =>
    env.sw.evaluate(() => {
      chrome.runtime.sendMessage = globalThis.__realSend;
      globalThis.__letGo();
    });
  // A Stop the offscreen document refuses, or never answers, says so and keeps focus; the cast
  // stays listed. The worker's send to the document is what fails.
  for (const [does, wait, ms] of [
    ['refuses', false, 6000],
    ['never answers', true, 15000],
  ]) {
    await sendDoes('STOP_SESSION', { wait, error: 'refused by the rig' });
    await keyPress(pf, lib.lead('stop_cast_named'), 'Kitchen');
    await lib.sleep(500);
    // Busy holds for a moment after the answer, and ignores a press until it clears.
    const stopFailed = await until(async () => {
      const said = (await pf.text()).includes(lib.part('cast_stop_failed'));
      const busy = await pf.eval(
        `return document.activeElement.getAttribute('aria-busy') === 'true'`,
      );
      return said && !busy ? focusNow(pf) : null;
    }, ms);
    const listed = await pf.eval(`return chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' })
      .then((r) => r.casts.length)`);
    if (!wait) await shot(pf, '11c-stop-failed');
    check(
      `a Stop the offscreen document ${does} says so, keeps the cast, and focus stays on it`,
      stopFailed?.name.startsWith(lib.lead('stop_cast_named')) &&
        stopFailed.tile.includes('Kitchen') &&
        listed === 2,
      { stopFailed, listed, text: await pf.text() },
    );
    await letGo();
  }

  await keyPress(pf, lib.lead('stop_cast_named'), 'Kitchen');
  const nextTitle = await until(async () => {
    const now = await focusNow(pf);
    return now.tag === 'H3' && now.tile.includes('Bedroom') ? now : null;
  }, 8000);
  check(
    "Stop with another cast running moves focus straight to that cast's title, not its Stop",
    nextTitle?.trail.length === 1,
    nextTitle ?? (await focusNow(pf)),
  );
  await pf.key('Enter');
  await lib.sleep(1000);
  const afterStopTwice =
    await pf.eval(`return chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' })
    .then((r) => r.casts.length)`);
  check(
    'a second press of Enter after Stop leaves the next cast running',
    afterStopTwice === 1,
    afterStopTwice,
  );
  // Bedroom is the other cast's only room, so that cast ends before this one is listed. Until
  // this one plays the bar must stay as pressed: Starting…, with nothing else to press.
  await pf.castThisTab();
  await chooseOnly(pf, 'Bedroom');
  const endsLine = lib.t('hint_end_cast', { count: 1, names: 'Bedroom' });
  const endsSaid = await until(async () => (await pf.text()).includes(endsLine));
  check("taking a cast's only room says that the cast ends", endsSaid, await pf.text());
  await pf.record(`${BAR} const busy = (b) => b.getAttribute('aria-busy') === 'true';
    return { now: buttons.filter((b) => !b.disabled && !busy(b)).map(nameOf).join('|'),
      busy: buttons.some(busy) }`);
  await keyPress(pf, lib.t('target_speaker'));
  const tookIt = await until(
    () =>
      pf.eval(`return !document.getElementById('this-tab')
      && document.querySelector('[id^="cast-"]')?.innerText.includes('Bedroom')`),
    8000,
  );
  const barSaid = changes(await pf.recorded());
  const pressedAt = barSaid.findIndex((said) => said.busy);
  check(
    "taking a cast's only room says Starting… until it plays, with nothing else to press",
    tookIt && pressedAt >= 0 && barSaid.slice(pressedAt).every((said) => said.now === ''),
    { tookIt, barSaid },
  );
  await keyPress(pf, lib.lead('stop_cast_named'));
  const allStopped = await until(async () => !(await pf.text()).includes(lib.t('active_casts')));
  check('the focus pass leaves no cast running', allStopped, await pf.text());
  // As after every Stop in this walk: the rooms regroup before the next pass reads them.
  await lib.sleep(1500);

  {
    // Cast is pressed in one tab, and the popup opened on another before that cast is listed.
    // (Switching tabs shuts a popup, so the first one is gone by then.)
    pf.close();
    await tab.bringToFront();
    const po = await env.popup({ dark });
    await chooseOnly(po, 'Kitchen');
    await sendDoes('START_PLAYBACK', { wait: true });
    await keyPress(po, lib.t('target_speaker'));
    await lib.sleep(200);
    problems.push(...po.problems);
    po.close();
    await focusTab.bringToFront();
    let pn = await env.popup({ dark });
    // Kitchen is being taken by that start, which no popup knows of yet.
    await chooseRooms(pn, ['Bedroom', 'Kitchen']);
    const ticked = async () => (await pickerRows(pn)).filter((r) => r.checked).map((r) => r.name);
    const before = await barOf(pn);
    await letGo();
    await until(async () => (await barOf(pn)).length === 2, 9000);
    const kept = { before, bar: await barOf(pn), ticked: await ticked() };
    check(
      'rooms being chosen stay when another tab starts to cast, less the one it took',
      kept.before.length === 1 &&
        kept.bar[0]?.name === lib.t('cancel') &&
        kept.ticked.join() === 'Bedroom',
      kept,
    );

    // A start that fails late, with "Add a room" opened meanwhile.
    await sendDoes('START_CAPTURE', { wait: true, error: 'error_cast_failed' });
    await keyPress(pn, lib.t('target_speaker'));
    await pn.click('[id^="cast-"] button', lib.t('add_room'));
    const whileStarting = await barOf(pn);
    await letGo();
    check(
      'a start keeps its bar when Add a room is opened: Starting…, and Cancel off',
      whileStarting.length === 2 && whileStarting[0].off && whileStarting[1].busy,
      whileStarting,
    );
    const failedSaid = await until(
      async () => (await pn.text()).includes(lib.part('castbar_lead_cast_failed')),
      8000,
    );
    await shot(pn, '11d-start-failed');
    check('and a start that then fails says so', failedSaid, await pn.text());

    // A room on its way into a cast is that cast's.
    await pn.clickRoom('Bathroom');
    await keyPress(pn, lib.t('add_n_rooms', { count: 1 }));
    await pn.click('[data-sticky-bar] button', lib.t('cancel'));
    await pn.castThisTab();
    const onItsWay = (await pickerRows(pn)).find((row) => row.name === 'Bathroom');
    check(
      'a room joining another cast is not chosen, and names that cast',
      !onItsWay.checked && onItsWay.text.includes('Test tone'),
      onItsWay,
    );

    // "Add a room" opened on the only cast while this tab's start runs, and the start works.
    await chooseOnly(pn, 'Bedroom');
    await sendDoes('START_PLAYBACK', { wait: true });
    await keyPress(pn, lib.t('target_speaker'));
    await pn.click('[id^="cast-"] button', lib.t('add_room'));
    await letGo();
    const tilesNow = () => pn.eval(`return document.querySelectorAll('[id^="cast-"]').length`);
    await until(async () => (await tilesNow()) === 2 && (await barOf(pn))[1]?.busy === false);
    const adding = { bar: await barOf(pn), rooms: (await pickerRows(pn)).map((r) => r.name) };
    check(
      'a list opened during a start is still there once the new cast is listed',
      adding.bar[1]?.name === lib.t('add_room') && adding.rooms.length > 0,
      adding,
    );
    const stopFromElsewhere = (own) =>
      pn.eval(
        `const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
        const { casts } = await chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' });
        const { tabId } = casts.find((cast) => (cast.tabId === tab.id) === args.own);
        await chrome.runtime.sendMessage({ type: 'STOP_CAST', payload: { tabId } });`,
        { own },
      );
    await stopFromElsewhere(true);
    await until(async () => (await tilesNow()) === 1);
    await pn.click('[data-sticky-bar] button', lib.t('cancel'));
    await pn.castThisTab();

    // The other cast ends: the rooms stay, and there is nothing for Cancel to go back to.
    const shown = (await pickerRows(pn)).length;
    await keyPress(pn, lib.lead('stop_cast_named'));
    const alone = await until(async () => {
      const bar = await barOf(pn);
      return bar.length === 1 && bar;
    }, 8000);
    const left = { shown, still: (await pickerRows(pn)).length, bar: await barOf(pn) };
    check(
      'when the last cast ends the rooms stay, and Cancel goes',
      alone && shown > 0 && left.still === shown,
      left,
    );

    // The last cast ends by itself while focus is on "Cast this tab", which goes with it.
    problems.push(...pn.problems);
    pn.close();
    await tab.bringToFront();
    const pl = await env.popup({ dark });
    await chooseOnly(pl, 'Kitchen');
    await keyPress(pl, lib.t('target_speaker'));
    await until(async () => (await pl.text()).includes(lib.t('active_casts')), 9000);
    problems.push(...pl.problems);
    pl.close();
    await focusTab.bringToFront();
    pn = await env.popup({ dark });
    await until(async () => (await barOf(pn))[0]?.name === lib.t('cast_this_tab'));
    await pn.eval(`document.querySelector('[data-sticky-bar] button').focus()`);
    await stopFromElsewhere(false);
    const headFocus = await focusOn(pn, 'H2', '');
    const cameBack = await until(async () => (await pickerRows(pn)).length > 0);
    check(
      "when the last cast ends by itself this tab's rooms come up, and focus goes to the tab's title",
      Boolean(headFocus) && cameBack,
      { headFocus, cameBack },
    );
    problems.push(...pn.problems);
    pn.close();
    await lib.sleep(1500);
  }
  problems.push(...p.problems, ...pf.problems);
  pf.close();
  p.close();
  await focusTab.close();
  await tab.bringToFront();

  // ── An app the desktop app casts, on this computer ────────────────────
  p = await env.popup({ dark });
  const study = async () => (await pickerRows(p)).find((row) => row.name === 'Study')?.text ?? '';
  await until(study);
  // The popup from its first frame on: Cast and its line come together, each at its place. Only an
  // opening whose rooms are there by then says so: with later ones it says it is loading first,
  // and there is nothing for a line to say.
  await p.cdp.send('Page.addScriptToEvaluateOnNewDocument', {
    source: lib.everyFrame(`const bar = document.querySelector('[data-sticky-bar]');
      const cast = bar && [...bar.querySelectorAll('button')].at(-1);
      const line = bar?.querySelector('p');
      const rooms = document.querySelector('label input[type=checkbox]') ? 'rooms' : 'loading';
      if (cast) return [rooms, ...[cast.getBoundingClientRect().top,
        line?.getBoundingClientRect().height ?? 0].map(Math.round)].join(' ')`),
  });
  let opening;
  for (let i = 0; i < 5 && !opening?.[0]?.startsWith('rooms'); i++) {
    await p.cdp.send('Page.reload');
    await until(study);
    await lib.sleep(600);
    opening = await p.recorded();
  }
  check(
    'as the popup opens Cast is at its place from the first frame, under its line',
    opening.length > 10 && new Set(opening).size === 1 && /^rooms .* [1-9]\d*$/.test(opening[0]),
    { frames: opening.length, seen: [...new Set(opening)] },
  );
  // Where every room's row and Cast are.
  const places = () =>
    p.eval(`return [...document.querySelectorAll('label:has(input[type=checkbox])'),
        ...document.querySelectorAll('[data-sticky-bar] button')]
      .map((el) => { const r = el.getBoundingClientRect(); return [r.top, r.height]; }).join(' ')`);
  const placesFree = await places();
  await lib.control('/app_cast?room=Study&app=Spotify:1');
  const appCasting = `${lib.t('speaker_availability_casting_lead')} Spotify`;
  const appNamed = await until(async () => (await study()).includes(appCasting));
  await shot(p, '28-app-cast-named');
  check('a room playing an app from this computer names the app', appNamed, await study());
  const placesCasting = await places();
  check(
    'its status takes the place kept for it: no row moves, nor Cast',
    placesCasting === placesFree,
    {
      free: placesFree,
      casting: placesCasting,
    },
  );
  await chooseOnly(p, 'Study');
  const appEnds = lib.t('hint_end_cast', { count: 1, names: 'Study' });
  const barLine = () => p.eval(`return document.querySelector('[data-sticky-bar] p')?.innerText`);
  check(
    'and taking the room says that its cast ends',
    await until(async () => (await barLine())?.includes(appEnds)),
    { want: appEnds, saw: await barLine() },
  );
  await lib.control('/stop_all');
  check(
    'once it stops the room is free again',
    await until(async () => (await barLine()) === playsIn('Study')),
    { row: await study(), line: await barLine() },
  );
  problems.push(...p.problems);
  p.close();
  await lib.sleep(1500);

  // ── Rooms joining and leaving casts, over and over (rooms.mjs) ────────
  problems.push(...(await roomsPass(env, { check, shot, dark })));
  problems.push(...(await lastCastPass(env, { check, shot, dark })));

  // ── Low delay, chosen for each cast (low-delay.mjs) ───────────────────
  problems.push(...(await lowDelayPass(env, { check, shot, dark })));

  // ── What other people do, with the list at its end ────────────────────
  // The words of the bar's line take one row or more. Scrolled to its end once, the list must
  // stay where it is through all of them.
  p = await env.popup({ dark });
  await until(async () => (await pickerRows(p)).length > 0);
  const groupUp = () => lib.control('/regroup?member=Bedroom&coordinator=Bathroom');
  await groupUp();
  await chooseOnly(p, 'Bathroom');
  const leaves = lib.t('cast_leaves_group', { count: 1, name: 'Bathroom' });
  const restarts = lib.t('cast_music_restarts', { names: 'Bedroom' });
  const stops = lib.t('hint_replace_source', { count: 1, names: 'Bathroom' });
  const atEnd = [];
  for (const [act, line] of [
    [groupUp, leaves],
    [() => lib.control('/play_music?room=Bathroom'), `${leaves} ${restarts}`],
    [() => lib.control('/standalone?room=Bedroom'), stops],
    [groupUp, `${leaves} ${restarts}`],
  ]) {
    await act();
    const saw = await until(async () => (await barLine()) === line);
    await lib.sleep(300);
    if (atEnd.length === 0) {
      await p.eval(`const s = document.querySelector('[data-scroller] [data-scroller]');
        s.scrollTo({ top: s.scrollHeight, behavior: 'instant' })`);
    }
    const rows = await p.eval(`const words = document.querySelector('[data-sticky-bar] p > span');
      return Math.round(words.getBoundingClientRect().height / parseFloat(getComputedStyle(words).lineHeight))`);
    const scrolled = await p.eval(
      `return document.querySelector('[data-scroller] [data-scroller]').scrollTop`,
    );
    atEnd.push({ line, saw: saw || (await barLine()), rows, scrolled, at: await places() });
  }
  await shot(p, '29-list-at-its-end');
  check(
    'with the list at its end neither a row nor Cast moves as the line above Cast changes',
    atEnd.every(({ saw, scrolled, at }) => saw === true && scrolled > 0 && at === atEnd[0].at),
    atEnd,
  );
  check(
    'and that line took one row and more',
    Math.min(...atEnd.map((x) => x.rows)) === 1 && Math.max(...atEnd.map((x) => x.rows)) > 1,
    atEnd,
  );
  problems.push(...p.problems);
  p.close();

  // ── The options page's layout at three windows (options.mjs) ──────────
  // Last: after it closes its tab, the toolbar popup finds no active window to open over.
  problems.push(...(await optionsPass(env, { check, shot, dark, scale })));
} catch (e) {
  check('the walk finished', false, String(e.stack ?? e));
} finally {
  await env.close();
  tone.close();
}

check('no console errors or exceptions', problems.length === 0, problems);
lib.finish(tag);
