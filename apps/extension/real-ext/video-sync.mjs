// The video sync pass of the real-extension check: a film (film.html) is cast to two rooms in one
// group, as usual and then with low delay, as chosen beside Cast. The room that leads is a fake speaker that plays in time.
// The film's sound has a note every second, and the speaker notes when it plays one, so the pass
// measures how late the sound arrives rather than going by what the extension says. It takes about a minute and a half, as a speaker is first
// measured 50 s into a cast with Low delay, and is no part of the default run. It starts its own
// companion, so BIN must name the companion test binary; `VIDEO_SYNC=1 run.sh` does that. Exit 1
// on any failure. See README.md.
import { readFileSync } from 'node:fs';
import http from 'node:http';
import * as lib from './lib.mjs';
import { chooseLowDelay } from './low-delay.mjs';
import { clickSwitch } from './options.mjs';
import { choose } from './rooms.mjs';

const { check } = lib;
/** The room that leads the group: only it fetches the sound, so only it is measured. */
const ROOM = 'Kitchen';
/** The other room, which comes first by name. */
const MEMBER = 'Bedroom';
/** What Low delay leaves a speaker holding, in ms (NEEDED_MS in thaumic-core). It starts with 415. */
const NEEDED = 180;
/** How late the sound is meant to arrive, in ms (TARGET_AUDIO_LATE_MS in the extension). */
const MEANT_LATE = 40;
/** How long the cast with Low delay is watched, in ms. */
const WATCH = 75_000;

const IN_STEP = lib.t('video_sync_status_synced');
/** Finds Fine-tune's Slider, which the popup has also while its fold is shut. */
const SLIDER = `const slider = [...document.querySelectorAll('input[type=range]')]
  .find((r) => r.getAttribute('aria-label') === args.fineTune);`;
const ARGS = {
  fineTune: lib.t('video_sync_trim', { speaker: ROOM }),
  phases: [lib.t('video_sync_status_acquiring'), IN_STEP],
};

/**
 * The median of some numbers.
 * @param {number[]} values - The numbers
 * @returns {number} Their median, NaN when there are none
 */
const median = (values) => values.toSorted((a, b) => a - b)[values.length >> 1] ?? NaN;

/**
 * What the popup says of video sync, the lead the page was last given, and what the speaker holds
 * and has played.
 * @param {import('./lib.mjs').Target} p - The popup
 * @returns {Promise<object>} `phase` is undefined without a cast, `lead` before the first
 */
async function look(p) {
  const said = await p.eval(
    `${SLIDER} const text = document.body.textContent;
    const { videoSyncLeads } = await chrome.storage.session.get('videoSyncLeads');
    return { phase: args.phases.find((x) => text.includes(x)), fineTune: Number(slider?.value),
      lead: Object.values(videoSyncLeads ?? {})[0]?.leadMs };`,
    ARGS,
  );
  const heard = JSON.parse(await lib.control(`/heard?room=${ROOM}`));
  return { at: Date.now(), ...said, ...heard };
}

/**
 * Loads the film afresh, casts it, does `during`, and stops the cast.
 * @param {'on' | 'off'} lowDelay - What is chosen beside Cast
 * @param {(p: import('./lib.mjs').Target, start: object) => Promise<void>} during - Given the
 *   popup, and what it showed first of the cast
 */
async function castFilm(lowDelay, during) {
  await page.bringToFront();
  await page.goto(`http://127.0.0.1:${lib.AUDIO_PORT}/`);
  if (!(await lib.until(() => page.evaluate(() => 'film' in window), 30_000))) {
    throw new Error('the film does not play');
  }
  const p = await env.popup();
  const skip = lib.t('onboarding.skip');
  if ((await p.text()).includes(skip)) {
    await p.click('button', skip);
    await lib.sleep(1200);
  }
  await choose(p, [ROOM, MEMBER]);
  await chooseLowDelay(p, lowDelay);
  await p.click('button', lib.t('target_speaker'));
  const casting = async () => (await look(p)).phase !== undefined;
  if (!(await lib.until(casting, 10_000))) {
    throw new Error(`no video sync in the popup: ${await p.text()}`);
  }
  await during(p, await look(p));
  await p.click('button', lib.t('stop_cast'));
  await lib.until(async () => !(await casting()));
  p.close();
}

/**
 * Watches the cast with Low delay past the moment the speaker is measured and the surplus it holds
 * is left out.
 * @param {import('./lib.mjs').Target} p - The popup
 * @param {object} first - What it showed first of the cast
 */
async function watchLowDelay(p, first) {
  const seen = [first];
  await p.shot('video-sync-locking');
  while (seen.at(-1).at < first.at + WATCH) {
    await lib.sleep(400);
    seen.push(await look(p));
  }
  await p.shot('video-sync-in-step');
  const last = seen.at(-1);

  const led = seen.find((s) => s.lead !== undefined);
  const inStep = seen.find((s) => s.phase === IN_STEP);
  // The speaker holds less all at once. At the start it is still filling up.
  const leftOut = seen.find((s) => s.at > first.at + 10_000 && s.holds_ms < 300);
  const after = (s) => (s ? `${Math.round((s.at - first.at) / 1000)} s` : 'never');
  const [phases, leads] = ['phase', 'lead'].map((key) => {
    const known = seen.map((s) => s[key]).filter((x) => x !== undefined);
    return known.filter((x, i) => x !== known[i - 1]);
  });

  check(
    'low delay: the speaker is left holding what it needs, and never runs dry',
    leftOut && Math.abs(last.holds_ms - NEEDED) < 40 && last.ran_dry === 0,
    { leftOut: after(leftOut), holds: last.holds_ms, ranDry: last.ran_dry },
  );
  // The companion says so as it begins to leave the surplus out, which takes as long as the surplus
  // lasts: a look between the two sees "In step" first.
  check(
    'low delay: video sync locks on, and is in step once the surplus is left out',
    phases.join() === ARGS.phases.join() && inStep.at > leftOut?.at - 1000,
    { phases, inStep: after(inStep), leftOut: after(leftOut) },
  );
  check('low delay: the page is given one lead for the whole cast', leads.length === 1, leads);
  if (!led || !leftOut || !inStep) return;

  // How late the speaker played each note, against where the film's player was at that moment.
  const clock = await page.evaluate(() => window.film.clock);
  const notes = last.marks.map((at) => {
    const near = clock.filter(([wall]) => Math.abs(wall - at) < 300);
    const place = at - median(near.map(([wall, film]) => wall - film));
    return { at, late: ((place + 250) % 1000) - 250 };
  });
  const lateFrom = (from, to) =>
    Math.round(median(notes.filter(({ at }) => at > from && at < to).map((n) => n.late)));
  // A note is heard a moment after the change that moved it, so none near one is counted.
  const unled = lateFrom(0, led.at - 500);
  const locking = lateFrom(led.at + 2000, leftOut.at - 1000);
  const synced = lateFrom(inStep.at + 1000, last.at);
  check(
    'low delay: the sound comes earlier by the lead the page was given',
    Math.abs(unled - locking - led.lead) < 20,
    { unled, locking, lead: led.lead },
  );
  check(
    'low delay: in step, the sound arrives with the picture',
    Math.abs(synced - MEANT_LATE) < 30,
    synced,
  );
  console.log(
    `      lead ${led.lead} ms after ${after(led)}, left out after ${after(leftOut)}, in step ` +
      `after ${after(inStep)}; sound late by ${unled}, then ${locking}, then ${synced} ms`,
  );
}

process.env.REALEXT_ROOMS = `${ROOM},${MEMBER}`;
process.env.REALEXT_GROUPS = `${ROOM}+${MEMBER}`;
const companion = await lib.startCompanion();
const film = http.createServer((_, res) => {
  res.setHeader('content-type', 'text/html');
  res.end(readFileSync(new URL('film.html', import.meta.url)));
});
film.listen(lib.AUDIO_PORT, '127.0.0.1');
const env = await lib.launch({ profile: 'video-sync' });
const page = env.ctx.pages()[0];
try {
  await lib.control(`/plays_in_time?room=${ROOM}`);
  await env.allowAllSites();
  const o = await env.options();
  const settings = env.ctx.pages().find((x) => x.url().includes('/src/options/'));
  const flip = async (key) => {
    await settings.bringToFront();
    await clickSwitch(o, lib.t(key));
    await lib.sleep(800);
  };
  await o.click('label', lib.t('audio_mode_high'));
  await flip('video_sync_enable');
  await flip('low_delay_enable');

  let tuned;
  await castFilm('off', async (p) => {
    await p.eval(
      `${SLIDER} slider.value = 200;
      for (const type of ['input', 'change']) slider.dispatchEvent(new Event(type, { bubbles: true }));`,
      ARGS,
    );
    await lib.sleep(400);
    tuned = (await look(p)).fineTune;
  });
  await castFilm('on', async (p, first) => {
    check(
      'low delay: Fine-tune starts at 0, whatever it is for other casts to that speaker',
      tuned === 200 && first.fineTune === 0,
      { tuned, now: first.fineTune },
    );
    await watchLowDelay(p, first);
  });
  await castFilm('off', async (_, { fineTune }) =>
    check('without low delay: Fine-tune is what it was', fineTune === tuned, { fineTune, tuned }),
  );
} catch (e) {
  check('the video sync pass finished', false, String(e.stack ?? e));
} finally {
  await env.close();
  film.close();
  await lib.stopCompanion(companion);
}
lib.finish('video sync');
