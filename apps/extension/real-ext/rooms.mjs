// The rooms pass of the real-extension check: rooms joining and leaving running casts, over and
// over, with the first event of every new subscription lost as the subscribe race loses it on real
// speakers. After each step every room of a cast must show its level within about a second, and
// every room's status in the picker must say what the household is doing: "In use" only for a room
// playing something that is not a cast. Run from check.mjs.
import * as lib from './lib.mjs';

/** How long a room in a cast may show "…" once it is listed. */
const LEVEL_MS = 1200;

/** How many times the add, remove and Undo round runs. */
const ROUNDS = 4;

/**
 * The room rows of every open CastTile: name and what its slider says.
 * @param {import('./lib.mjs').Target} p - The popup
 * @returns {Promise<Array<[string, string]>>} `[room, value]` per row ("…" when not known)
 */
async function castRows(p) {
  await p.eval(`document.querySelectorAll('details').forEach((d) => { d.open = true; })`);
  return p.eval(`return [...document.querySelectorAll('section input[type=range]')]
    .map((r) => [r.getAttribute('aria-label').replace(/ volume$/, ''), r.getAttribute('aria-valuetext')])
    .filter(([name]) => !name.includes(' + '))`);
}

/**
 * The rooms this browser casts to, per cast, from the background.
 * @param {import('./lib.mjs').Target} p - The popup
 * @returns {Promise<string[][]>} Room names per cast
 */
export function casts(p) {
  return p.eval(`return chrome.runtime.sendMessage({ type: 'GET_ACTIVE_CASTS' })
    .then((r) => r.casts.map((c) => c.speakerNames))`);
}

/**
 * Room names per cast in one line, whatever order they came in.
 * @param {string[][]} lists - Room names per cast
 * @returns {string} For example "Kitchen+Study | Office"
 */
const key = (lists) =>
  lists
    .map((l) => [...l].sort().join('+'))
    .sort()
    .join(' | ');

/**
 * The picker's rows: name, whether it is ticked, and all it says.
 * @param {import('./lib.mjs').Target} p - The popup
 * @returns {Promise<Array<{name: string, checked: boolean, text: string}>>} One per room
 */
export function pickerRows(p) {
  return p.eval(`return [...document.querySelectorAll('label')]
    .filter((l) => l.querySelector('input[type=checkbox]'))
    .map((l) => ({
      name: l.innerText.split('\\n')[0].trim(),
      checked: l.querySelector('input[type=checkbox]').checked,
      text: l.innerText,
    }))`);
}

/**
 * The rooms the household says play something that is not a cast: their group's coordinator is
 * playing a URI that is not one of the companion's streams.
 * @returns {Promise<Set<string>>} Room names
 */
async function inUseNow() {
  const rows = (await lib.control('/state'))
    .split('\n')
    .filter((l) => l.includes('\tcoord='))
    .map((l) => {
      const [name] = l.split('\t');
      const field = (key) =>
        l
          .split('\t')
          .find((f) => f.startsWith(key + '='))
          ?.slice(key.length + 1);
      return {
        name,
        playing: / Playing\t|\tPlaying\t/.test(l),
        coord: field('coord'),
        uri: field('uri') ?? '',
      };
    });
  const byName = new Map(rows.map((r) => [r.name, r]));
  const busy = new Set();
  for (const r of rows) {
    const lead = byName.get(r.coord) ?? r;
    if (lead.playing && lead.uri && !lead.uri.includes('/stream/')) busy.add(r.name);
  }
  return busy;
}

/**
 * Ticks exactly `names` in the picker.
 * @param {import('./lib.mjs').Target} p - The popup
 * @param {string[]} names - The rooms to tick
 */
export async function choose(p, names) {
  for (const row of await pickerRows(p)) {
    if (row.checked !== names.includes(row.name)) await p.clickRoom(row.name);
  }
}

/**
 * Adds rooms to the cast whose tile is shown.
 * @param {import('./lib.mjs').Target} p - The popup
 * @param {string[]} names - The rooms to add
 */
async function addRooms(p, names) {
  await p.click('button', lib.t('add_room'));
  await lib.sleep(500);
  for (const name of names) await p.clickRoom(name);
  await p.click('button', lib.t('add_n_rooms', { count: names.length }));
}

/**
 * Runs the rooms pass.
 * @param {object} env - What lib.launch() returned
 * @param {object} tools - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} tools.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} tools.shot - Saves a screenshot
 * @param {boolean} tools.dark - The colour scheme
 * @returns {Promise<string[]>} Console problems the popups logged
 */
export async function roomsPass(env, { check, shot, dark }) {
  const problems = [];
  const failures = { levels: [], inUse: [] };

  /**
   * Waits for the casts to hold `want` (room names per cast, any order), then checks that every
   * listed room shows its level within LEVEL_MS.
   * @param {import('./lib.mjs').Target} p - The popup
   * @param {string} step - What was done
   * @param {string[][]} want - The rooms per cast
   */
  async function levels(p, step, want) {
    const t0 = Date.now();
    let held;
    while (Date.now() - t0 < 8000) {
      held = await casts(p);
      if (key(held) === key(want)) break;
      await lib.sleep(150);
    }
    if (key(held) !== key(want)) {
      failures.levels.push({ step, want: key(want), held: key(held) });
      return;
    }
    const listed = Date.now();
    let rows;
    while (Date.now() - listed < LEVEL_MS + 3000) {
      rows = await castRows(p);
      const unknown = rows.filter(([, v]) => v === '…');
      if (rows.length > 0 && unknown.length === 0) return;
      const shown = rows.length > 0 && Date.now() - listed > LEVEL_MS;
      if (shown) break;
      await lib.sleep(100);
    }
    failures.levels.push({ step, rows });
  }

  /**
   * Checks that the rooms the picker says are "In use" match the household.
   * @param {import('./lib.mjs').Target} p - The popup, its picker showing
   * @param {string} step - What was done
   */
  async function inUse(p, step) {
    // Events settle within a pump tick and the time a transport state must hold.
    await lib.sleep(1500);
    const busy = await inUseNow();
    const rows = await pickerRows(p);
    const wrong = rows
      .filter((r) => /in use/i.test(r.text) !== busy.has(r.name))
      .map((r) => `${r.name}: ${/in use/i.test(r.text) ? 'says in use' : 'misses in use'}`);
    if (rows.length === 0) failures.inUse.push({ step, wrong: ['no picker rows'] });
    else if (wrong.length) failures.inUse.push({ step, wrong });
  }

  const groupingNow = async () =>
    (await lib.control('/state')).split('\n').find((l) => l.startsWith('grouping='));
  const before = await groupingNow();
  await lib.control('/knobs?initial_rc=0&initial_grc=0&initial_avt=0');
  const tab = await env.audioTab(await env.ctx.newPage());
  let p = await env.popup({ dark });

  // ── One cast: rooms leave, come back with Undo, and are added again ────
  const first = ['Kitchen', 'Living Room', 'Bedroom'];
  await choose(p, first);
  await p.click('button', lib.t('target_speaker'));
  await levels(p, 'cast to three rooms', [first]);
  let inCast = [...first];
  for (let round = 0; round < ROUNDS; round++) {
    const room = inCast[round % inCast.length];
    await p.click(`button[aria-label="Remove ${room}"]`);
    await lib.sleep([0, 300, 700, 1200][round % 4]);
    await p.click('button[aria-label^="Undo"]').catch(() => {});
    await levels(p, `round ${round}: remove ${room}, Undo`, [inCast]);

    const gone = inCast[(round + 1) % inCast.length];
    await p.click(`button[aria-label="Remove ${gone}"]`);
    inCast = inCast.filter((r) => r !== gone);
    await levels(p, `round ${round}: remove ${gone}`, [inCast]);
    await p.click('button', lib.t('add_room'));
    await lib.sleep(500);
    await inUse(p, `round ${round}: after ${gone} left`);
    await p.clickRoom(gone);
    await p.click('button', lib.t('add_n_rooms', { count: 1 }));
    inCast = [...inCast, gone];
    await levels(p, `round ${round}: add ${gone} back`, [inCast]);
  }
  await shot(p, '11-rooms-round');

  // ── A second tab casts to one room of the first cast, alone ───────────
  problems.push(...p.problems);
  p.close();
  const tab2 = await env.audioTab(await env.ctx.newPage());
  p = await env.popup({ dark });
  const taken = inCast[0];
  await p.castThisTab();
  await choose(p, [taken]);
  await p.click('button', lib.t('target_speaker'));
  const kept = inCast.filter((r) => r !== taken);
  await levels(p, `second tab takes ${taken} alone`, [kept, [taken]]);
  await shot(p, '12-rooms-second-cast');
  const both = await casts(p);
  const firstNow = both.find((c) => !c.includes(taken));
  check(
    'a cast that loses a room to another plays on in every room it keeps',
    both.length === 2 &&
      firstNow?.length === kept.length &&
      kept.every((r) => firstNow.includes(r)),
    { kept, casts: both },
  );

  // ── Stop both: nothing reads as in use but the music playing ──────────
  for (let i = 0; i < 2; i++) {
    await p.click('button[aria-label^="Stop"]').catch(() => {});
    await lib.sleep(1200);
  }
  await inUse(p, 'after Stop');
  const after = await groupingNow();
  check('after Stop every room is back in the Sonos group it was in', after === before, {
    before,
    after,
  });
  await shot(p, '13-rooms-stopped');

  // ── A room in a group of others cast alone: it leaves its group, and it has no level of
  // its own on record (its group's is its coordinator's). Below the start cap, its start
  // sets nothing, so nothing is read on the way ───────────────────────────────────────────
  await lib.control('/volume?room=Study&v=21');
  await lib.control('/regroup?member=Study&coordinator=Bedroom');
  await lib.control('/refresh');
  await lib.sleep(1000);
  problems.push(...p.problems);
  p.close();
  p = await env.popup({ dark });
  await choose(p, ['Study']);
  await p.click('button', lib.t('target_speaker'));
  await levels(p, 'a grouped room cast alone', [['Study']]);
  await shot(p, '14-rooms-alone');
  await p.click('button[aria-label^="Stop"]').catch(() => {});
  await lib.sleep(1200);
  problems.push(...p.problems);
  p.close();

  // ── A room that did not join goes with its cast: the tab's next cast starts without it ──
  p = await env.popup({ dark });
  await choose(p, ['Kitchen']);
  await p.click('button', lib.t('target_speaker'));
  await levels(p, 'a cast that a room does not join', [['Kitchen']]);
  const notJoined = lib.t('room_join_failed', { name: 'Study' });
  // The tile alone: what the popup says aloud stays in the page after it.
  const tile = () => p.eval(`return document.querySelector('[id^="cast-"]').innerText`);
  const studyDoesNotJoin = async () => {
    await lib.control('/refuse?room=Study&action=SetAVTransportURI');
    await addRooms(p, ['Study']);
    await lib.until(async () => (await tile()).includes(notJoined), 10000);
    await lib.control('/slow?room=Study&action=SetAVTransportURI&ms=0');
    return tile();
  };
  const firstCast = await studyDoesNotJoin();
  await shot(p, '15-rooms-not-joined');
  await p.click('button[aria-label^="Stop"]');
  await lib.sleep(1200);
  await choose(p, ['Kitchen']);
  await p.click('button', lib.t('target_speaker'));
  await levels(p, "the tab's next cast", [['Kitchen']]);
  const nextCast = await tile();
  await shot(p, '16-rooms-next-cast');
  check(
    "a room that did not join a cast is not in the tab's next one",
    firstCast.includes(notJoined) &&
      nextCast.includes('Kitchen') &&
      !nextCast.includes('Study') &&
      !nextCast.includes(lib.t('try_again')),
    { firstCast, nextCast },
  );

  // ── One that joins after all did not fail to: its row does not come back when it leaves ──
  const missed = await studyDoesNotJoin();
  await lib.control('/regroup?member=Study&coordinator=Kitchen');
  await lib.control('/refresh');
  await levels(p, 'a room that joins late', [['Kitchen', 'Study']]);
  const joinedLate = await tile();
  await p.click('button[aria-label="Remove Study"]');
  await levels(p, 'a room that joined late is removed', [['Kitchen']]);
  await lib.sleep(1000);
  const left = await tile();
  check(
    'a room that joined late does not say that it did not join once it leaves',
    missed.includes(notJoined) && !joinedLate.includes(notJoined) && !left.includes('Study'),
    { missed, joinedLate, left },
  );

  // ── Two are added, and the one that joined leaves while the other is still joining ──
  await lib.control('/slow?room=Bedroom&action=SetAVTransportURI&ms=9000');
  await addRooms(p, ['Study', 'Bedroom']);
  await lib.until(async () => key(await casts(p)) === 'Kitchen+Study', 8000);
  await lib.sleep(500);
  await lib.control('/standalone?room=Study');
  await lib.control('/refresh');
  await lib.until(async () => key(await casts(p)) === 'Kitchen', 8000);
  await lib.sleep(500);
  const others = (await castRows(p)).map(([name]) => name);
  check(
    'a room that joined and left is not joining again while another still is',
    others.includes('Bedroom') && !others.includes('Study'),
    others,
  );
  // The add is answered once Bedroom has joined, and says that both did.
  const listed = new Set();
  const rooms = async () => (await casts(p)).flat();
  const answered = await lib.until(async () => (await rooms()).includes('Bedroom'), 12000);
  for (const end = Date.now() + 1500; Date.now() < end; await lib.sleep(70)) {
    for (const name of await rooms()) listed.add(name);
  }
  check(
    'nor is it back in the cast once the other has joined',
    Boolean(answered) && !listed.has('Study'),
    [...listed],
  );
  await lib.control('/slow?room=Bedroom&action=SetAVTransportURI&ms=0');
  await p.click('button[aria-label^="Stop"]');
  await lib.sleep(1200);
  problems.push(...p.problems);
  p.close();

  // ── The lead of a group playing music is cast alone: Sonos hands the music to the room it
  // leaves, which has only ever followed (nothing recorded for it) and whose first event is
  // lost. It must still say "In use" ─────────────────────────────────────────────────────
  await lib.control('/regroup?member=Living%20Room&coordinator=Kitchen');
  await lib.control('/play_music?room=Kitchen');
  await lib.control('/refresh');
  await lib.control('/forget?room=Living%20Room');
  await lib.sleep(1000);
  p = await env.popup({ dark });
  await choose(p, ['Kitchen']);
  await p.click('button', lib.t('target_speaker'));
  await levels(p, 'the lead of a music group cast alone', [['Kitchen']]);
  await p.click('button', lib.t('add_room'));
  await lib.sleep(500);
  await inUse(p, 'the room left with the music');
  await shot(p, '17-rooms-inherited');
  await p.click('button', lib.t('cancel')).catch(() => {});
  await p.click('button[aria-label^="Stop"]').catch(() => {});
  await lib.sleep(1200);
  await inUse(p, 'after Stop, back with the music');
  problems.push(...p.problems);
  p.close();
  await tab2.close();
  await tab.close();
  await lib.control('/knobs?initial_rc=1&initial_grc=1&initial_avt=1');

  check(
    `every room of a cast shows its level within ${LEVEL_MS} ms, through adds, Removes, Undo and a second cast`,
    failures.levels.length === 0,
    failures.levels,
  );
  check(
    'every room says "In use" exactly when it plays something else, after Remove, Undo and Stop',
    failures.inUse.length === 0,
    failures.inUse,
  );
  return problems;
}

/**
 * The picker comes back with the rooms a cast ended with, one added and one removed: in the popup
 * that saw it all, in one opened after it, and in one opened while it ran.
 * @param {object} env - What lib.launch() returned
 * @param {object} tools - The check's helpers
 * @param {(name: string, ok: boolean, detail?: unknown) => void} tools.check - Records a check
 * @param {(target: object, step: string) => Promise<string>} tools.shot - Saves a screenshot
 * @param {boolean} tools.dark - The colour scheme
 * @returns {Promise<string[]>} Console problems the popups logged
 */
export async function lastCastPass(env, { check, shot, dark }) {
  const problems = [];
  const tab = await env.audioTab(await env.ctx.newPage());
  let p = await env.popup({ dark });

  const rowsShown = () => lib.until(async () => (await pickerRows(p)).length > 0);
  const ticked = async () =>
    key([(await pickerRows(p)).filter((r) => r.checked).map((r) => r.name)]);
  const holds = async (...names) => {
    const now = async () => key(await casts(p));
    if (!(await lib.until(async () => (await now()) === key([names]), 10000))) {
      throw new Error(`lastCastPass: the cast holds ${await now()}, not ${key([names])}`);
    }
    // "Add a room" is in the tile's fold, which a redraw shuts until the levels are in.
    await lib.until(async () => {
      const known = (await castRows(p)).every(([, level]) => level !== '…');
      return known && (await p.text()).includes(lib.t('add_room'));
    });
  };
  const stop = async () => {
    await p.click('button[aria-label^="Stop"]');
    await rowsShown();
    await lib.sleep(500);
  };
  const reopen = async () => {
    problems.push(...p.problems);
    p.close();
    p = await env.popup({ dark });
  };

  try {
    await choose(p, ['Bathroom', 'Kitchen']);
    await p.click('button', lib.t('target_speaker'));
    await holds('Bathroom', 'Kitchen');
    await addRooms(p, ['Living Room']);
    await holds('Bathroom', 'Kitchen', 'Living Room');
    await p.click('button[aria-label="Remove Bathroom"]');
    await holds('Kitchen', 'Living Room');

    await p.record(`return document.querySelector('[role=status]').textContent`);
    await stop();
    const cameBack = { open: await ticked() };
    await lib.sleep(1500);
    const said = [...new Set(await p.recorded())].join(' ');
    check(
      'Stop is said, and not that the rooms it brings back play',
      said.includes(lib.part('cast_stopped')) && !said.includes(lib.part('cast_plays_in')),
      said,
    );
    await shot(p, '18-rooms-come-back');
    await reopen();
    await rowsShown();
    cameBack.openedAfter = await ticked();

    await choose(p, ['Kitchen', 'Living Room']);
    await p.click('button', lib.t('target_speaker'));
    await holds('Kitchen', 'Living Room');
    await reopen();
    await stop();
    cameBack.openedDuring = await ticked();
    check(
      'the picker comes back with the rooms the cast ended with',
      Object.values(cameBack).every((names) => names === 'Kitchen+Living Room'),
      cameBack,
    );

    await choose(p, ['Kitchen']);
    await p.click('button', lib.t('target_speaker'));
    await holds('Kitchen');
    await reopen();
    await lib.control('/app_cast?room=Kitchen&app=Spotify:1');
    await rowsShown();
    await lib.sleep(1000);
    const taken = { casting: await ticked() };
    await lib.control('/stop_all');
    await lib.sleep(1000);
    await choose(p, ['Study']);
    await lib.control('/app_cast?room=Study&app=Spotify:1');
    await lib.until(async () => (await ticked()) === '');
    taken.idle = await ticked();
    check(
      'a room the desktop app takes is unticked, out of a cast or idle',
      Object.values(taken).join('') === '',
      taken,
    );
    await lib.control('/stop_all');
  } catch (error) {
    check('the Last cast pass runs to its end', false, error.message);
  } finally {
    problems.push(...p.problems);
    p.close();
    await tab.close();
  }
  return problems;
}
