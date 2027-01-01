// The low delay pass of the real-extension check: with Low delay on in Settings, every cast has its
// own choice beside Cast. Two tabs cast at once, one with low delay and one without, and what each
// asked the companion for is read in the companion's own log, whose path run.sh gives as
// COMPANION_LOG. The choice must be there as the popup opens, and be remembered. Run from check.mjs.
import { readFileSync } from 'node:fs';
import * as lib from './lib.mjs';
import { store } from './options.mjs';
import { casts, choose, pickerRows } from './rooms.mjs';

/** The choice beside Cast. */
const CHOICE = `[data-sticky-bar] button[aria-label="${lib.t('low_delay')}"]`;

/**
 * What the choice beside Cast shows.
 * @param {import('./lib.mjs').Target} p - The popup
 * @returns {Promise<'on' | 'off' | 'none'>} Its state, or none without one
 */
const choiceNow = (p) =>
  p.eval(
    `const pressed = document.querySelector(args.choice)?.getAttribute('aria-pressed');
    return { true: 'on', false: 'off' }[pressed] ?? 'none'`,
    { choice: CHOICE },
  );

/**
 * Has the choice beside Cast show `want`, with a press when it does not yet.
 * @param {import('./lib.mjs').Target} p - The popup
 * @param {'on' | 'off'} want - What it is to show
 */
export async function chooseLowDelay(p, want) {
  if ((await choiceNow(p)) !== want) await p.click(CHOICE);
}

/**
 * What every cast so far asked the companion for, and what it was given, in order.
 * @returns {string[]} For each, "true true", "false false" or "true false"
 */
const streams = () =>
  [
    ...readFileSync(process.env.COMPANION_LOG, 'utf8').matchAll(
      /low delay asked=(\w+) given=(\w+)/g,
    ),
  ].map(([, asked, given]) => `${asked} ${given}`);

/**
 * Runs the low delay pass.
 * @param {object} env - What lib.launch() returned
 * @param {object} tools - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} tools.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} tools.shot - Saves a screenshot
 * @param {boolean} tools.dark - The colour scheme
 * @returns {Promise<string[]>} Console problems the popups logged
 */
export async function lowDelayPass(env, { check, shot, dark }) {
  const problems = [];
  // Alone in their groups and silent, so the line above Cast says only where the cast plays.
  const [withIt, without] = ['Study', 'Bedroom'];
  for (const room of [withIt, without]) await lib.control(`/standalone?room=${room}`);
  await lib.control('/refresh');
  const tab = await env.audioTab(await env.ctx.newPage());
  let second;
  let p = await env.popup({ dark });

  const reopen = async () => {
    problems.push(...p.problems);
    p.close();
    p = await env.popup({ dark });
  };
  const chooseRoom = async (room) => {
    await lib.until(async () => (await pickerRows(p)).length > 0);
    await choose(p, [room]);
  };
  const bar = async () => ({
    choice: await choiceNow(p),
    line: await p.eval(`return document.querySelector('[data-sticky-bar] p')?.innerText`),
  });
  const says = (room, choice) => {
    const key = choice === 'on' ? 'cast_plays_in_low_delay' : 'cast_plays_in';
    return { choice, line: lib.t(key, { names: room }) };
  };
  const comesTo = async (name, want) => {
    let seen;
    const same = await lib.until(async () => {
      seen = await bar();
      return seen.choice === want.choice && seen.line === want.line;
    });
    check(name, same, { seen, want });
  };
  const castsNow = async () => (await casts(p)).length;
  const cast = async (count) => {
    await p.click('[data-sticky-bar] button', lib.t('target_speaker'));
    if (!(await lib.until(async () => (await castsNow()) === count, 10_000))) {
      throw new Error(`${await castsNow()} casts, not ${count}: ${await p.text()}`);
    }
  };

  try {
    await chooseRoom(withIt);
    await comesTo('with Low delay off there is no choice beside Cast', says(withIt, 'none'));

    await store(p, { lowDelay: true });
    await p.cdp.send('Page.addScriptToEvaluateOnNewDocument', {
      source:
        lib.everyFrame(`const buttons = [...document.querySelectorAll('[data-sticky-bar] button')];
        const cast = buttons.find((b) => !b.hasAttribute('aria-pressed'));
        const choice = buttons.find((b) => b.hasAttribute('aria-pressed'));
        if (!cast) return;
        const { left, width } = cast.getBoundingClientRect();
        return [left, width, choice?.getAttribute('aria-pressed')].join(' ')`),
    });
    await p.cdp.send('Page.reload');
    await lib.sleep(600);
    await chooseRoom(withIt);
    const opening = await p.recorded();
    check(
      'as the popup opens the low delay choice is beside Cast from the first frame, and on',
      opening.length > 10 && new Set(opening).size === 1 && opening[0].endsWith(' true'),
      { frames: opening.length, seen: [...new Set(opening)] },
    );
    await comesTo('while it is on the line above Cast says so', says(withIt, 'on'));
    await shot(p, '30-low-delay-on');
    const before = streams().length;
    await cast(1);

    second = await env.audioTab(await env.ctx.newPage(), '?red');
    await reopen();
    await p.castThisTab();
    await chooseRoom(without);
    await comesTo('after a cast with low delay the choice is still on', says(without, 'on'));
    await chooseLowDelay(p, 'off');
    await comesTo('a press turns it off, and the line says no more of it', says(without, 'off'));
    await shot(p, '30b-low-delay-off');
    await reopen();
    await p.castThisTab();
    await chooseRoom(without);
    await comesTo('opened again, the popup remembers that it is off', says(without, 'off'));
    await cast(2);

    const asked = streams().slice(before);
    check(
      'of two casts at once, the companion is asked for low delay by the one it was chosen for',
      asked.join() === 'true true,false false',
      asked,
    );
    const tiles = await p.eval(
      `return [...document.querySelectorAll('[id^="cast-"]')].map((tile) => ({
        text: tile.innerText,
        bolt: Boolean(tile.querySelector('[role="img"][aria-label="${lib.t('low_delay')}"]')),
      }))`,
    );
    check(
      'and only that one has the bolt, where it names its rooms',
      tiles.length === 2 && tiles.every(({ text, bolt }) => bolt === text.includes(withIt)),
      tiles,
    );
    await shot(p, '30c-low-delay-two-casts');

    for (const left of [1, 0]) {
      await p.click('button[aria-label^="Stop"]');
      await lib.until(async () => (await castsNow()) === left);
      await lib.sleep(500);
    }
    await chooseRoom(without);
    await chooseLowDelay(p, 'on');
    await reopen();
    await chooseRoom(without);
    await comesTo('and, turned on again, that it is on', says(without, 'on'));
  } catch (error) {
    check('the low delay pass runs to its end', false, error.message);
  } finally {
    await store(p, { lowDelay: false });
    problems.push(...p.problems);
    p.close();
    await second?.close();
    await tab.close();
  }
  return problems;
}
