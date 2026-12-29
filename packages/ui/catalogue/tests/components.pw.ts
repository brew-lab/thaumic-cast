/*
 * Behaviour of the popup's components (DESIGN.md §5–§7, Phase 3), on the catalogue page in a
 * real browser: the start level, the room rows, the picker, the cast bar, the notice slot and
 * the tiles. The shell's scrolling and scroll padding are in popup.pw.ts.
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { durationOf, openSections } from './open';

const light = (page: Page, id: string): Locator => page.locator(`#${id} [data-scheme="light"]`);

/**
 * The bounding box of an element, or a failure.
 * @param el - The element
 * @returns Its box
 */
async function box(el: Locator): Promise<{ x: number; y: number; width: number; height: number }> {
  const b = await el.boundingBox();
  if (!b) throw new Error('not laid out');
  return b;
}

test.beforeEach(async ({ page }) => {
  await openSections(page, '/?theme=light');
});

/* -------------------------------------------------------------- StartLevel */

test('the arrow opens the start slider in place, turns and keeps focus', async ({ page }) => {
  const section = light(page, 'start-level');
  const arrow = section.getByRole('button', { name: 'Living Room start level' }).first();
  await expect(arrow).toHaveAttribute('aria-expanded', 'false');
  await arrow.focus();
  await page.keyboard.press('Enter');
  await expect(arrow).toHaveAttribute('aria-expanded', 'true');
  await expect(arrow).toBeFocused();
  await expect(arrow.locator('svg')).toHaveCSS('rotate', '180deg');
  const slider = section.getByRole('slider', { name: 'Living Room start level' }).first();
  await expect(slider).toHaveAttribute('aria-valuetext', '30, capped from 72');
  const line = slider.locator(
    `xpath=ancestor::*[@id="${await arrow.getAttribute('aria-controls')}"]`,
  );
  await expect(line).toHaveCount(1);
});

test('a level set by hand wins, and the slider says the level now', async ({ page }) => {
  const section = light(page, 'start-level');
  const slider = section.getByRole('slider', { name: 'Study start level' }).last();
  await slider.focus();
  await page.keyboard.press('ArrowDown');
  await expect(slider).toHaveAttribute('aria-valuetext', '17, now 18');
});

test('while the level is not known the slider starts at the limit, or waits with none', async ({
  page,
}) => {
  const section = light(page, 'start-level');
  const limited = section.getByRole('slider', { name: 'Bedroom start level' });
  await expect(limited).toHaveValue('30');
  await expect(limited).toBeEnabled();
  await expect(limited).toHaveAttribute(
    'aria-valuetext',
    'not known yet; starts no louder than 30',
  );
  const free = section.getByRole('slider', { name: 'Attic start level' });
  await expect(free).toBeDisabled();
  await expect(free).toHaveAttribute('aria-valuetext', 'not known yet');
});

/* ------------------------------------------------------------ RoomRow pick */

/**
 * One row of the pick section's table of states.
 * @param page - The page
 * @param column - rest (not chosen), chosen, or open (with the start level open)
 * @param name - The room, named after what it shows
 * @returns The row
 */
const picked = (page: Page, column: 'rest' | 'chosen' | 'open', name: string): Locator =>
  light(page, 'room-row-pick')
    .locator(`[data-states="${column}"] [data-room]`)
    .filter({ has: page.getByText(name, { exact: true }) });

test('the whole pick row is one checkbox: name, level, start, status, then its group', async ({
  page,
}) => {
  const quiet = picked(page, 'rest', 'Quiet').getByRole('checkbox');
  await expect(quiet).toHaveAccessibleName(/^Quiet ?, at 14 now$/);
  await expect(quiet).not.toBeChecked();
  // The words under the name are the checkbox's too: a press on them chooses the room.
  await picked(page, 'rest', 'Busy').getByText('In use').click();
  await expect(picked(page, 'rest', 'Busy').getByRole('checkbox')).toBeChecked();

  const named = async (column: 'rest' | 'chosen', name: string, words: RegExp): Promise<void> =>
    expect(picked(page, column, name).getByRole('checkbox')).toHaveAccessibleName(words);
  await named('rest', 'Busy and loud', /^Busy and loud ?, at 62 now, ?In use$/);
  await named('chosen', 'Busy and loud', /^Busy and loud ?, at 62 now, starts at 30, ?In use$/);
  await named(
    'rest',
    'Busy, and leading its group',
    /^Busy, and leading its group ?, not known yet, ?In use ?, Grouped with Kitchen$/,
  );
  // A cast's Sonos group is its own rooms, so it is left out, whether or not there is a title.
  await named('chosen', 'In our cast, and loud', /starts at 30, ?Casting: Radio 4$/);
  await named('chosen', 'In our cast, with no title', /at 14 now, ?Casting$/);
  await named(
    'chosen',
    'Fixed volume',
    /^Fixed volume ?, fixed level; turn the amplifier instead$/,
  );
});

test('only a chosen room shows where it starts, and only when that is another level', async ({
  page,
}) => {
  const level = (column: 'rest' | 'chosen', name: string): Locator =>
    picked(page, column, name).locator('[class*="_level_"] > :last-child');
  await expect(level('rest', 'Louder than the limit')).toHaveText('62');
  await expect(level('chosen', 'Louder than the limit')).toHaveText('62 → 30');
  await expect(level('rest', 'Start level set by hand')).toHaveText('14');
  await expect(level('chosen', 'Start level set by hand')).toHaveText('14 → 40');
  await expect(level('chosen', 'Quiet')).toHaveText('14');
  await expect(level('chosen', 'Volume not known yet')).toHaveText('…');
  await expect(level('chosen', 'Fixed volume')).toHaveText('Fixed');
});

test('a Sonos group is heard on a pick row, never drawn', async ({ page }) => {
  const row = picked(page, 'rest', 'Grouped, nothing playing');
  await expect(row.getByRole('checkbox')).toHaveAccessibleName(/Grouped with Kitchen$/);
  const group = await box(row.getByText('Grouped with Kitchen'));
  expect(Math.max(group.width, group.height)).toBeLessThanOrEqual(1);
});

test('a chosen room has its start level outside the label, and a fixed one has none', async ({
  page,
}) => {
  const row = picked(page, 'chosen', 'Louder than the limit');
  const arrow = row.getByRole('button', { name: 'Louder than the limit start level' });
  // Measured against the row, as the press may scroll the page.
  const at = async (el: Locator): Promise<number[]> => {
    const [b, r] = [await box(el), await box(row)];
    return [b.x - r.x, b.y - r.y, b.width, b.height];
  };
  const name = row.getByText('Louder than the limit', { exact: true });
  await arrow.scrollIntoViewIfNeeded();
  const before = { name: await at(name), arrow: await at(arrow) };
  await arrow.click();
  const slider = row.getByRole('slider');
  await expect(slider).toBeVisible();
  // Opening it moves nothing above, and is no press on the row under the arrow.
  expect(await at(name)).toEqual(before.name);
  expect(await at(arrow)).toEqual(before.arrow);
  await expect(row.getByRole('checkbox')).toBeChecked();
  // The slider lines up with the name.
  expect(Math.abs((await box(slider)).x - (await box(name)).x)).toBeLessThan(1);
  await expect(picked(page, 'chosen', 'Fixed volume').getByRole('button')).toHaveCount(0);
  await expect(picked(page, 'rest', 'Louder than the limit').getByRole('button')).toHaveCount(0);
});

test("a cast's title is cut to the line, after its word; a long name wraps to three lines", async ({
  page,
}) => {
  const row = picked(page, 'chosen', 'In our cast');
  const status = row.locator('[class*="_status_"]');
  expect(await status.evaluate((el) => el.scrollWidth > el.clientWidth)).toBe(true);
  const [place, word, arrow] = [
    await box(status),
    await box(status.getByText('Casting:', { exact: true })),
    await box(row.getByRole('button')),
  ];
  expect(word.x).toBeCloseTo(place.x, 0);
  expect(place.x + place.width).toBeLessThanOrEqual(arrow.x + 0.5);
  const lines = (name: string | RegExp): Promise<number> =>
    light(page, 'room-row-pick')
      .locator('[data-states="chosen"] [class*="_name_"]')
      .filter({ hasText: name })
      .evaluate((el) =>
        Math.round(el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight)),
      );
  expect(await lines('Quiet')).toBe(1);
  expect(await lines(/Back of the House$/)).toBe(2);
  expect(await lines(/as You Go In$/)).toBe(3);
});

/* ------------------------------------------------------------ RoomRow cast */

test('a cast row: mute, volume and Remove in order, and no Remove on the last room', async ({
  page,
}) => {
  const section = light(page, 'room-row-cast');
  const kitchen = section.getByRole('group', { name: 'Kitchen' });
  const names = await kitchen
    .locator('button, input')
    .evaluateAll((els) => els.map((e) => e.getAttribute('aria-label')));
  expect(names).toEqual(['Mute Kitchen', 'Kitchen volume', 'Remove Kitchen']);
  const study = section.getByRole('group', { name: 'Study' }).first();
  await expect(study.getByRole('button', { name: 'Remove Study' })).toHaveCount(0);
});

test('mute keeps one name and says its state with aria-pressed', async ({ page }) => {
  const mute = light(page, 'room-row-cast').getByRole('button', { name: 'Mute Living Room' });
  await expect(mute).toHaveAttribute('aria-pressed', 'true');
  await mute.click();
  await expect(mute).toHaveAttribute('aria-pressed', 'false');
});

test('a joining row is inert, busy and named so', async ({ page }) => {
  const group = light(page, 'room-row-cast').getByRole('group', { name: 'Bedroom is joining…' });
  await expect(group).toHaveAttribute('aria-busy', 'true');
  // Mute and the slider keep their places, drawn disabled; Remove's column is kept empty.
  await expect(group.getByRole('button')).toHaveCount(1);
  await expect(group.getByRole('button')).toBeDisabled();
  await expect(group.getByRole('slider')).toBeDisabled();
  expect(await group.locator('[inert]').count()).toBe(1);
});

test('a failed room says so once: in its line, or by its name once that is dismissed', async ({
  page,
}) => {
  const section = light(page, 'room-row-cast');
  const row = (name: string): Locator => section.locator(`[data-room="RINCON_${name}"]`);
  const failed = row('BEDROOM').last();
  await expect(failed.getByText('Bedroom did not join')).toBeVisible();
  await expect(failed.getByRole('button', { name: 'Try again' })).toBeVisible();
  await expect(failed.getByText('Did not join', { exact: true })).toHaveCount(0);
  await expect(row('PATIO').getByText('Did not join', { exact: true })).toBeVisible();
  await expect(row('PATIO').getByRole('button', { name: 'Try again' })).toHaveCount(0);
});

test("a status coming and going moves no cast row, whatever its room's name", async ({ page }) => {
  const heights = await light(page, 'room-row-cast')
    .locator('[data-room]')
    .evaluateAll((rows) =>
      rows
        .map((row) => ({ row, place: row.querySelector('[class*="_status_"]')! }))
        .filter(({ place }) => place.childNodes.length > 0)
        .map(({ row, place }) => {
          const before = row.getBoundingClientRect().height;
          place.replaceChildren();
          return [before, row.getBoundingClientRect().height];
        }),
    );
  expect(heights.length).toBeGreaterThanOrEqual(5);
  for (const [before, after] of heights) expect(after).toBe(before);
});

/* ------------------------------------------------------------ RoomRow list */

test('a RoomList is a labelled list of its rows, and nothing in it is focusable', async ({
  page,
}) => {
  const list = light(page, 'room-row-list').getByRole('list', { name: 'Rooms that answered' });
  await expect(list).toHaveCount(2);
  await expect(list.first().getByRole('listitem')).toHaveCount(4);
  await expect(list.first().locator('button, input, a, [tabindex]')).toHaveCount(0);
});

/* ------------------------------------------------------------- MediaHeader */

test('a tile head is one disclosure button named by its text', async ({ page }) => {
  const section = light(page, 'media-header');
  const head = section.getByRole('button', { name: 'Album title Kitchen + Living Room' });
  await expect(head).toHaveAttribute('aria-expanded', 'false');
  await head.click();
  await expect(head).toHaveAttribute('aria-expanded', 'true');
});

test("the band takes its colour from the artwork; on a red band Stop stays, on the band's tonal step", async ({
  page,
}) => {
  const section = light(page, 'media-header');
  const bg = async (name: string): Promise<string> =>
    section
      .getByRole('button', { name: new RegExp(`^${name}`) })
      .first()
      .evaluate((el) => getComputedStyle(el.closest('[style*="--art-h"]')!).backgroundColor);
  expect(await bg('Video title Kitchen')).not.toEqual(await bg('Neon title'));
  // The red guard keeps Stop in the head row (§11 call 94); its fill is not the band's.
  const red = section.getByRole('button', { name: /^Film title TV Room/ });
  const band = red.locator('xpath=ancestor::*[contains(@style,"--art-h")][1]');
  const stop = band.getByRole('button', { name: 'Stop casting Film title' });
  await expect(stop).toHaveCount(1);
  // The danger container is the band's lightness; the band's tonal step stands apart from it.
  const lightness = await stop.evaluate((el) => {
    const l = (color: string): number => {
      const probe = document.createElement('canvas').getContext('2d')!;
      probe.fillStyle = color;
      probe.fillRect(0, 0, 1, 1);
      const [r, g, b] = [...probe.getImageData(0, 0, 1, 1).data].map((v) => {
        const c = v / 255;
        return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    return {
      stop: l(getComputedStyle(el).getPropertyValue('--btn-bg')),
      band: l(getComputedStyle(el.closest('[style*="--art-h"]')!).backgroundColor),
    };
  });
  // Relative luminance: the fill is at least 1.15:1 off the band (the danger container is ~1:1).
  expect((lightness.band + 0.05) / (lightness.stop + 0.05)).toBeGreaterThanOrEqual(1.15);
});

test('the TabCard title is a heading only when there is no disclosure', async ({ page }) => {
  const section = light(page, 'media-header');
  const heading = section.getByRole('heading', { name: 'Video title', level: 3 });
  await expect(heading).toHaveAttribute('tabindex', '-1');
  await expect(section.getByRole('heading', { name: 'Album title' })).toHaveCount(0);
});

/* ------------------------------------------------------------- GroupVolume */

test('the master shows the mean and the fold summary lists the levels', async ({ page }) => {
  const section = light(page, 'group-volume');
  const master = section.getByRole('slider', { name: 'Kitchen + Living Room + TV Room volume' });
  await expect(master.first()).toHaveAttribute('aria-valuetext', '34');
  await expect(
    section.getByText('Kitchen 30 · Living Room muted · TV Room 25').first(),
  ).toBeAttached();
  await expect(section.getByText('Kitchen may cut out · Patio 46')).toBeVisible();
});

test('the levels are in the heading only while the fold is shut, and it stays put', async ({
  page,
}) => {
  const heading = light(page, 'group-volume')
    .locator('summary')
    .filter({ hasText: /^2 rooms/ })
    .first();
  await expect(heading).toHaveText('2 roomsKitchen may cut out · Patio 46');
  const label = heading.getByText('2 rooms', { exact: true });
  await heading.scrollIntoViewIfNeeded();
  const before = [await box(heading), await box(label)];
  await heading.click();
  await expect(heading).toHaveText('2 rooms');
  expect([await box(heading), await box(label)]).toEqual(before);
  await heading.click();
  await expect(heading).toContainText('Patio 46');
});

test("the open master runs the full width: it starts with the rows' sliders and ends past them", async ({
  page,
}) => {
  // The master keeps no empty Remove slot (§11 call 94, which reverses call 91's master).
  const open = light(page, 'group-volume').locator('details[open]').first();
  const group = open.locator('xpath=ancestor::div[contains(@class, "_group_")][1]');
  const master = await box(
    group.getByRole('slider', { name: 'Kitchen + Living Room + TV Room volume' }).first(),
  );
  const row = await box(open.getByRole('group', { name: 'Kitchen' }).getByRole('slider').first());
  expect(Math.abs(master.x - row.x)).toBeLessThanOrEqual(0.5);
  expect(master.x + master.width - (row.x + row.width)).toBeGreaterThanOrEqual(24);
});

test("a lone room's line runs the full width: it keeps no empty Remove slot", async ({ page }) => {
  // Only rows beside other rows keep the slot (§11 call 94): the lone row's Slider ends where
  // the master's does (the card's full width), past the end of a row that keeps the slot.
  const section = light(page, 'group-volume');
  const groupOf = (el: Locator): Locator =>
    el.locator('xpath=ancestor::div[contains(@class, "_group_")][1]');
  const loneSlider = section.getByRole('group', { name: 'Kitchen' }).first().getByRole('slider');
  const open = section.locator('details[open]').first();
  const masterSlider = groupOf(open)
    .getByRole('slider', { name: 'Kitchen + Living Room + TV Room volume' })
    .first();
  const rowSlider = open.getByRole('group', { name: 'Kitchen' }).getByRole('slider').first();
  const loneGroup = await box(groupOf(loneSlider));
  const openGroup = await box(groupOf(open));
  const end = (b: { x: number; width: number }, g: { x: number }): number => b.x + b.width - g.x;
  const lone = end(await box(loneSlider), loneGroup);
  expect(Math.abs(lone - end(await box(masterSlider), openGroup))).toBeLessThanOrEqual(0.5);
  expect(lone - end(await box(rowSlider), openGroup)).toBeGreaterThanOrEqual(24);
});

test('a lone room has no Remove, and each of several rooms has one', async ({ page }) => {
  const section = light(page, 'group-volume');
  const one = section.getByRole('group', { name: 'Kitchen' }).first();
  await expect(one.getByRole('button', { name: 'Remove Kitchen' })).toHaveCount(0);
  const open = section.locator('details[open]').first();
  await expect(open.getByRole('button', { name: /^Remove / })).toHaveCount(3);
});

test("the focus ring of an open fold's last control is drawn whole", async ({ page }) => {
  const folds = light(page, 'group-volume').locator('details[open]');
  const add = folds.getByRole('button', { name: 'Add a room', expanded: false }).first();
  await add.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect(add).toBeFocused();
  await page.waitForTimeout(300);
  // The ring's outer line: 2 to 4 px under the button, clear of its bevelled corners.
  const { x, y, width, height } = await box(add);
  const clip = { x: x + width / 2 - 10, y: Math.ceil(y + height) + 2, width: 20, height: 1 };
  const ring = await page.screenshot({ clip });
  await add.evaluate((el) => el.blur());
  await page.waitForTimeout(300);
  expect((await page.screenshot({ clip })).equals(ring)).toBe(false);
});

test('Add a room opens the add list of pick rows, with no sets', async ({ page }) => {
  const section = light(page, 'group-volume');
  const add = section.getByRole('button', { name: 'Add a room' }).first();
  await expect(add).toHaveAttribute('aria-expanded', 'false');
  await add.click();
  await expect(add).toHaveAttribute('aria-expanded', 'true');
  const list = section.getByRole('group', { name: 'Add to this cast' }).first();
  await expect(list.getByRole('checkbox')).toHaveCount(2);
  await expect(add).toHaveAttribute('aria-controls', (await list.getAttribute('id')) ?? 'none');
});

test('a flush Button inside an open fold keeps its whole surface', async ({ page }) => {
  // "Add a room" reaches back past the text column by its pull; the fold clips only its
  // height, so the surface's inline-start edge is still painted and still takes a press.
  const section = light(page, 'group-volume');
  const add = section.locator('details[open]').getByRole('button', { name: 'Add a room' });
  await add.first().scrollIntoViewIfNeeded();
  const b = await box(add.first());
  const hit = await page.evaluate(
    ({ x, y }) => document.elementFromPoint(x, y)?.closest('button')?.textContent ?? null,
    { x: b.x + 2, y: b.y + b.height / 2 },
  );
  expect(hit).toContain('Add a room');
});

/* --------------------------------------------------------------- VideoSync */

test('Video sync is one name with its Badge, and Fine-tune holds the trim', async ({ page }) => {
  const section = light(page, 'video-sync');
  await expect(
    section.getByRole('switch', { name: 'Video sync In step', exact: true }),
  ).toBeChecked();
  const trim = section.getByRole('slider', { name: 'Fine-tune for Living Room' });
  await expect(trim).toHaveCount(1);
  await expect(trim).toHaveAttribute('aria-valuetext', 'Sound 120 ms earlier');
  await expect(section.locator('[aria-live], [role="alert"], [role="status"]')).toHaveCount(0);
});

test('Cannot sync says why with the Switch, offers Reload page only for a reload, and has no Fine-tune', async ({
  page,
}) => {
  const section = light(page, 'video-sync');
  const pcm = section.getByRole('switch', { name: 'Video sync Cannot sync', exact: true }).first();
  await expect(pcm).toHaveAccessibleDescription(/Only PCM casts keep good enough time/);
  const reload = section.getByRole('button', { name: 'Reload page' });
  // The VideoSync row is the nearest ancestor holding a Switch.
  const reloadRow = reload.locator('xpath=ancestor::div[.//*[@role="switch"]][1]');
  await expect(reloadRow).toContainText('This page was open before video sync was on.');
  await expect(reloadRow.getByRole('slider')).toHaveCount(0);
  await expect(section.getByRole('button', { name: 'Reload page' })).toHaveCount(1);
  await expect(section.getByRole('slider')).toHaveCount(1);
});

test('Try again moves focus to the Switch and says the new phase once', async ({ page }) => {
  const section = light(page, 'video-sync');
  await page.evaluate(() => {
    const region = document.querySelector('[role="status"]')!;
    const said: string[] = [];
    (window as unknown as { said: string[] }).said = said;
    new MutationObserver(() => said.push(region.textContent ?? '')).observe(region, {
      childList: true,
      characterData: true,
      subtree: true,
    });
  });
  await section.getByRole('button', { name: 'Try again' }).click();
  const focused = section.locator('[role="switch"]:focus');
  await expect(focused).toHaveAccessibleName('Video sync Locking on…');
  await expect(section.getByRole('button', { name: 'Try again' })).toHaveCount(0);
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { said: string[] }).said))
    .toContain('Video sync. Locking on…');
  await page.waitForTimeout(500);
  const said = await page.evaluate(() => (window as unknown as { said: string[] }).said);
  expect(said.filter((m) => m.startsWith('Video sync.'))).toHaveLength(1);
});

/* ------------------------------------------- PopupHeader, CastBar, NoticeSlot */

test('the header is the h1, its status beside a dot, and Settings', async ({ page }) => {
  const section = light(page, 'popup-header');
  await expect(section.getByRole('heading', { level: 1, name: 'Thaumic Cast' })).toHaveCount(7);
  // Six plain, and one marked for an update.
  await expect(section.getByRole('button', { name: 'Settings', exact: true })).toHaveCount(6);
  await expect(
    section.getByRole('button', { name: 'Settings, update available', exact: true }),
  ).toHaveCount(1);
  await expect(section.getByText(/^\d+$/)).toHaveCount(0);
  await expect(section.locator('[aria-live], [role="alert"], [role="status"]')).toHaveCount(0);
});

test('the CastBar keeps no empty line: with no line it ends at Cast', async ({ page }) => {
  const section = light(page, 'cast-bar');
  const empty = section.getByRole('button', { name: 'Cast', exact: true }).last();
  const full = section.getByRole('button', { name: 'Cast to 4 rooms' });
  // The button, its place in the row, the row, the bar.
  const barOf = (button: typeof empty) => button.locator('xpath=../../..');
  const [a, barA] = [await box(empty), await box(barOf(empty))];
  expect(Math.abs(barA.y + barA.height - (a.y + a.height))).toBeLessThan(1);
  await expect(barOf(empty).locator('p')).toHaveCount(0);
  await expect(barOf(full).locator('p')).toHaveCount(1);
});

test('add mode names Add with the cast, and a failure sits above Cast', async ({ page }) => {
  const section = light(page, 'cast-bar');
  await expect(section.getByRole('button', { name: 'Add 2 rooms to Album title' })).toBeVisible();
  const cancel = section.getByRole('button', { name: 'Cancel' });
  await expect(cancel).toBeEnabled();
  const lead = await box(section.getByText('The cast did not start'));
  const cast = await box(section.getByRole('button', { name: 'Cast to 2 rooms' }).last());
  expect(lead.y).toBeLessThan(cast.y);
  await section.getByRole('button', { name: 'Dismiss' }).click();
  await expect(section.getByText('The cast did not start')).toHaveCount(0);
});

test('Cancel is disabled while the add runs, as it would not take it back', async ({ page }) => {
  const section = light(page, 'cast-bar');
  await section.getByRole('button', { name: 'Add 2 rooms to Album title' }).click();
  await expect(section.getByRole('button', { name: 'Cancel' })).toBeDisabled();
});

test('the slot draws its first item in full and the rest as lines', async ({ page }) => {
  const section = light(page, 'notice-slot');
  await expect(section.getByRole('region', { name: 'Kitchen may cut out soon' })).toHaveCount(1);
  await expect(
    section.getByRole('button', { name: 'Kitchen may cut out soon: open this cast' }),
  ).toHaveCount(1);
  await expect(section.locator('[aria-live], [role="alert"]')).toHaveCount(0);
});

/* -------------------------------------------------------------- RoomPicker */

test('a set replaces the choice and reads pressed while the choice equals it', async ({ page }) => {
  const picker = light(page, 'room-picker').getByRole('group', { name: 'Cast to' }).first();
  const last = picker.getByRole('button', { name: /^Last cast/ });
  await expect(last).toHaveAttribute('aria-pressed', 'true');
  await picker.getByRole('button', { name: /^Everywhere/ }).click();
  await expect(picker.getByRole('checkbox', { checked: true })).toHaveCount(4);
  await expect(last).toHaveAttribute('aria-pressed', 'false');
});

test('the rooms fold from 8: shut shows only the chosen rooms', async ({ page }) => {
  const picker = light(page, 'room-picker').getByRole('group', { name: 'Cast to' }).nth(2);
  await expect(picker.getByText('3 of 14 chosen')).toBeVisible();
  await expect(picker.getByRole('checkbox')).toHaveCount(3);
  await expect(picker.getByRole('searchbox')).toHaveCount(0);
});

test('the search filters and never unticks, and counts the chosen rooms it hides', async ({
  page,
}) => {
  const picker = light(page, 'room-picker').getByRole('group', { name: 'Cast to' }).nth(3);
  const search = picker.getByRole('searchbox', { name: 'Find a room' });
  await expect(search).toHaveValue('room');
  await expect(
    picker.getByText('2 chosen rooms are hidden by the search. They stay chosen.'),
  ).toBeVisible();
  await search.fill('kit');
  await expect(picker.getByRole('checkbox')).toHaveCount(1);
  await expect(picker.getByRole('checkbox', { name: /^Kitchen/ })).toBeChecked();
  await search.press('Escape');
  await expect(picker.getByRole('checkbox')).toHaveCount(14);
  await expect(picker.getByRole('checkbox', { checked: true })).toHaveCount(3);
});

test('not connected, the fieldset is disabled and says why', async ({ page }) => {
  const section = light(page, 'room-picker');
  const off = section.locator('fieldset[disabled]');
  await expect(off).toHaveCount(1);
  await expect(off.getByText('Rooms are listed here once the companion answers.')).toBeVisible();
});

test('the save form names the set, and says when it has no name', async ({ page }) => {
  const section = light(page, 'room-picker');
  const field = section.getByRole('textbox', { name: 'Name this set' });
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await expect(field).toHaveAccessibleDescription(/A set needs a name\./);
});

/* ------------------------------------------------------- TabCard, CastTile */

test('the TabCard is a section named by its h2 title', async ({ page }) => {
  const section = light(page, 'tab-card');
  const card = section.getByRole('region', { name: 'Video title' }).first();
  await expect(card.getByRole('heading', { level: 2, name: 'Video title' })).toBeVisible();
  await expect(card.getByRole('group', { name: 'Cast to' })).toBeVisible();
});

test('the TabCard is its head alone while another tab casts', async ({ page }) => {
  const cards = light(page, 'tab-card').getByRole('region', { name: 'Video title' });
  await expect(cards).toHaveCount(2);
  const head = cards.last();
  await expect(head.getByRole('heading', { level: 2, name: 'Video title' })).toBeVisible();
  await expect(head.getByRole('group')).toHaveCount(0);
  await expect(head.getByRole('checkbox')).toHaveCount(0);
});

test('the TabCard shows no live dot: nothing goes out to speakers until it casts', async ({
  page,
}) => {
  // StatusDot live is for sound going out (§11 call 94); a running cast's tile shows it.
  const live = '[class*="_live_"]';
  await expect(light(page, 'tab-card').locator(live)).toHaveCount(0);
  await expect(light(page, 'media-header').locator(live).first()).toBeAttached();
  const tile = light(page, 'cast-tile').getByRole('region', { name: 'Video title' });
  await expect(tile.locator(live).first()).toBeAttached();
});

test('a single cast is open with no chevron; Stop is named by the title', async ({ page }) => {
  const tile = light(page, 'cast-tile').getByRole('region', { name: 'Video title' });
  await expect(tile.getByRole('button', { name: /^Video title/ })).toHaveCount(0);
  await expect(tile.getByRole('button', { name: 'Stop casting Video title' })).toBeVisible();
  await expect(tile.getByRole('button', { name: 'Go to tab: Video title' })).toBeVisible();
});

test('a compact tile opens in place: the head and Stop stay the same elements', async ({
  page,
}) => {
  const tile = light(page, 'cast-tile').getByRole('region', { name: 'Mix title' });
  const head = tile.getByRole('button', { name: /^Mix title/ });
  await expect(head).toHaveAttribute('aria-expanded', 'false');
  await head.evaluate((el) => el.setAttribute('data-test-same', ''));
  await tile
    .getByRole('button', { name: 'Stop casting Mix title' })
    .evaluate((el) => el.setAttribute('data-test-same', ''));
  await head.click();
  await expect(head).toHaveAttribute('aria-expanded', 'true');
  await expect(tile.locator('[data-test-same]')).toHaveCount(2);
  const body = await head.getAttribute('aria-controls');
  await expect(tile.locator(`[id="${body}"]`)).toBeVisible();
  await expect(tile.getByRole('button', { name: 'Go to tab: Mix title' })).toBeVisible();
});

test('with no band, the head row sits at one spot open and compact', async ({ page }) => {
  const specimen = light(page, 'cast-tile').locator('[data-specimen="no-art"]');
  // Artwork start and Stop end, from the card's own edges.
  const insets = (title: string) =>
    specimen.getByRole('region', { name: title }).evaluate((card) => {
      const edge = card.getBoundingClientRect();
      const stop = card.querySelector('button[aria-label^="Stop casting"]')!;
      const art = card.querySelector('[class*="artwork"]')!;
      return {
        stop: Math.round(edge.right - stop.getBoundingClientRect().right),
        art: Math.round(art.getBoundingClientRect().left - edge.left),
      };
    });
  const open = await insets('Tone title');
  const compact = await insets('Hum title');
  expect(open).toEqual(compact);
  expect(open.stop).toBeGreaterThanOrEqual(12);
});

test('the open band bleeds to the card, and its head row sits where it does compact', async ({
  page,
}) => {
  const section = light(page, 'cast-tile');
  const insets = (title: string) =>
    section
      .getByRole('region', { name: title })
      .first()
      .evaluate((card) => {
        const edge = card.getBoundingClientRect();
        const line = parseFloat(getComputedStyle(card).borderTopWidth);
        const band = card.querySelector('[style*="--art-h"]')?.getBoundingClientRect();
        const stop = card.querySelector('button[aria-label^="Stop casting"]')!;
        const art = card.querySelector('[class*="artwork"]')!;
        return {
          band: band && [band.left - edge.left, band.top - edge.top, edge.right - band.right],
          line,
          stop: Math.round(edge.right - stop.getBoundingClientRect().right),
          art: Math.round(art.getBoundingClientRect().left - edge.left),
        };
      });
  const open = await insets('Album title');
  const compact = await insets('Mix title');
  expect(open.band).toEqual([open.line, open.line, open.line]);
  expect(compact.band).toBeUndefined();
  expect({ stop: open.stop, art: open.art }).toEqual({ stop: compact.stop, art: compact.art });
});

test('Stop sits at one spot in the head row: one room on a red band, three rooms, compact', async ({
  page,
}) => {
  // The red guard once moved Stop under a red band (§11 call 94): it stays in the head row.
  const section = light(page, 'cast-tile');
  const spot = (title: string) =>
    section
      .getByRole('region', { name: title })
      .first()
      .evaluate((card) => {
        const edge = card.getBoundingClientRect();
        const stop = card
          .querySelector('button[aria-label^="Stop casting"]')!
          .getBoundingClientRect();
        const art = card.querySelector('[class*="artwork"]')!.getBoundingClientRect();
        const band = card.querySelector('[style*="--art-h"]')?.getBoundingClientRect();
        return {
          top: Math.round(stop.top - edge.top),
          end: Math.round(edge.right - stop.right),
          // The head row's middle is the artwork's.
          row: Math.abs(stop.top + stop.height / 2 - (art.top + art.height / 2)) <= 1,
          onBand:
            !band ||
            (stop.top >= band.top && stop.bottom <= band.bottom && stop.right <= band.right),
        };
      });
  const red = await spot('Film title');
  expect(red).toEqual(await spot('Album title'));
  expect(red).toEqual(await spot('Mix title'));
  expect(red.row && red.onBand).toBe(true);
});

/** The colours the skip specimen shows at one moment, as premultiplied RGBA 0–255. */
interface BandColours {
  /** The band's background. */
  bg: number[];
  /** The title's ink. */
  title: number[];
}

/** One change of track on the skip specimen. */
interface Skip {
  /** What was shown when the press came. */
  before: BandColours;
  /** How long the band's fade and the title's each run, in ms; null where it does not fade. */
  fades: { bg: number | null; title: number | null };
  /** What is shown at each part of the fade; without a fade, what is shown at once. */
  shown: BandColours[];
}

/**
 * Presses "Change track" on the skip specimen and reads its colours at parts of the fade. The
 * fades are the page's own transitions, held from the moment they start and set to each part
 * in turn, so neither the clock nor the frames an engine happens to draw decide what is read.
 * They stay held at the last part, so a further skip comes at that moment of the fade.
 * @param specimen - The skip specimen
 * @param parts - The parts of the fade to read, from 0 to 1
 * @returns The change
 */
async function skipTrack(specimen: Locator, parts: number[]): Promise<Skip> {
  return specimen.evaluate(async (root, parts) => {
    const probe = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
    const rgba = (color: string): number[] => {
      probe.clearRect(0, 0, 1, 1);
      probe.fillStyle = color;
      probe.fillRect(0, 0, 1, 1);
      // Premultiplied, so a nearly clear colour reads as nearly clear, whatever its hue.
      const [r, g, b, a] = probe.getImageData(0, 0, 1, 1).data;
      return [(r * a) / 255, (g * a) / 255, (b * a) / 255, a];
    };
    const title = root.querySelector<HTMLElement>('[id$="-title"]')!;
    // The band is the head's own element, there with or without a band.
    const band = title.closest<HTMLElement>('[class*="head"] > div > div')!;
    const colours = () => ({
      bg: rgba(getComputedStyle(band).backgroundColor),
      title: rgba(getComputedStyle(title).color),
    });
    const fadeOf = (el: Element, property: string): Animation | undefined =>
      el
        .getAnimations()
        .find((a) => a instanceof CSSTransition && a.transitionProperty === property);
    const length = (fade?: Animation): number | null =>
      fade ? Number(fade.effect!.getComputedTiming().endTime) : null;

    const before = colours();
    [...root.querySelectorAll('button')].find((b) => b.textContent === 'Change track')!.click();
    // Preact draws the change in a microtask, so this is still the task of the press: no frame
    // has been drawn, and no time has passed for the fades.
    await Promise.resolve();
    const [bg, ink] = [fadeOf(band, 'background-color'), fadeOf(title, 'color')];
    const shown = parts.map((part) => {
      for (const fade of [bg, ink]) {
        fade?.pause();
        if (fade) fade.currentTime = length(fade)! * part;
      }
      return colours();
    });
    return { before, fades: { bg: length(bg), title: length(ink) }, shown };
  }, parts);
}

const apart = (a: number[], b: number[]): number =>
  Math.max(...a.map((v, i) => Math.abs(v - b[i])));

test('a new track cross-fades the band over --dur-change; a quick skip turns from where it is', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const specimen = light(page, 'cast-tile').locator('[data-specimen="track-skip"]');
  const dur = await durationOf(specimen, '--dur-change');
  expect(dur).toBeGreaterThan(100);
  const fades = { bg: dur, title: dur };

  // Pastel to neon: the band and the title's ink start at the colour shown, pass through
  // colours that are neither end, and land on neon after the duration.
  const change = await skipTrack(specimen, [0, 0.3, 1]);
  await expect(specimen).toHaveAttribute('data-track', '1');
  expect(change.fades).toEqual(fades);
  const [start, mid, end] = change.shown;
  expect(apart(start.bg, change.before.bg)).toBeLessThanOrEqual(1);
  expect(apart(start.title, change.before.title)).toBeLessThanOrEqual(1);
  expect(apart(start.bg, end.bg)).toBeGreaterThan(20);
  expect(Math.min(apart(mid.bg, start.bg), apart(mid.bg, end.bg))).toBeGreaterThan(4);
  expect(Math.min(apart(mid.title, start.title), apart(mid.title, end.title))).toBeGreaterThan(0);

  // Neon to red, then part way there to no artwork: the band turns from the colour shown, so
  // it neither jumps nor flashes back, and only ever nears the end of its fade.
  const red = await skipTrack(specimen, [0, 0.3]);
  expect(apart(red.shown[0].bg, end.bg)).toBeLessThanOrEqual(1);
  expect(apart(red.shown[1].bg, end.bg)).toBeGreaterThan(4);
  const clear = await skipTrack(specimen, [0, 0.1, 0.2, 0.3, 0.5, 0.7, 1]);
  await expect(specimen).toHaveAttribute('data-track', '3');
  expect(clear.fades.bg).toBe(dur);
  expect(apart(clear.before.bg, red.shown[1].bg)).toBe(0);
  expect(apart(clear.shown[0].bg, clear.before.bg)).toBeLessThanOrEqual(1);
  const left = clear.shown.map((c) => apart(c.bg, clear.shown.at(-1)!.bg));
  expect(left[0]).toBeGreaterThan(20);
  expect(left).toEqual([...left].sort((a, b) => b - a));
  expect(clear.shown.at(-1)!.bg[3]).toBe(0);

  // Under reduced motion --dur-change is 0: nothing fades, and the band is there at once.
  await page.emulateMedia({ reducedMotion: 'reduce' });
  const instant = await skipTrack(specimen, [0]);
  await expect(specimen).toHaveAttribute('data-track', '0');
  expect(instant.fades).toEqual({ bg: null, title: null });
  expect(apart(instant.shown[0].bg, change.before.bg)).toBeLessThanOrEqual(1);
});

test('opening a tile puts its band up at once, though a new band fades (§11 calls 83, 99)', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const head = light(page, 'cast-tile')
    .getByRole('region', { name: 'Mix title' })
    .getByRole('button', { name: /^Mix title/ });
  const colours = await head.evaluate(
    (el) =>
      new Promise<string[]>((resolve) => {
        const band = el.closest<HTMLElement>('[class*="head"] > div > div')!;
        const seen: string[] = [];
        (el as HTMLElement).click();
        const tick = (): void => {
          seen.push(getComputedStyle(band).backgroundColor);
          if (seen.length < 20) requestAnimationFrame(tick);
          else resolve(seen);
        };
        requestAnimationFrame(tick);
      }),
  );
  expect(new Set(colours).size).toBe(1);
  expect(colours[0]).not.toBe('rgba(0, 0, 0, 0)');
});

test('the slot line on a compact tile opens it', async ({ page }) => {
  const tile = light(page, 'cast-tile').getByRole('region', { name: 'Album title' }).last();
  await tile.getByRole('button', { name: 'Kitchen may cut out soon: open this cast' }).click();
  await expect(tile.getByRole('region', { name: 'Kitchen may cut out soon' })).toBeVisible();
});

/* ----------------------------------------------------------------- SetList */

test('a set renames in place, refuses an empty name and gives focus back', async ({ page }) => {
  const list = light(page, 'set-list').getByRole('list').first();
  await list.getByRole('button', { name: 'Rename Downstairs' }).click();
  const field = list.getByRole('textbox', { name: 'Name this set' });
  await expect(field).toBeFocused();
  await field.fill('');
  await list.getByRole('button', { name: 'Save' }).click();
  await expect(list.getByText('A set needs a name.')).toBeVisible();
  await expect(field).toHaveAttribute('aria-invalid', 'true');
  await field.fill('Ground floor');
  await field.press('Enter');
  await expect(list.getByRole('button', { name: 'Rename Ground floor' })).toBeFocused();
  await expect(list.getByText('Downstairs')).toHaveCount(0);
});

test('Escape cancels Rename and gives focus back to it', async ({ page }) => {
  const list = light(page, 'set-list').getByRole('list').first();
  await list.getByRole('button', { name: 'Rename Downstairs' }).click();
  const field = list.getByRole('textbox', { name: 'Name this set' });
  await expect(field).toBeFocused();
  await field.press('Escape');
  await expect(field).toHaveCount(0);
  await expect(list.getByRole('button', { name: 'Rename Downstairs' })).toBeFocused();
});

test('Remove takes a set out at once, and Undo puts it back where it was', async ({ page }) => {
  const section = light(page, 'set-list');
  const list = section.getByRole('list').first();
  const names = () =>
    list
      .locator('li')
      .evaluateAll((rows) => rows.map((r) => (r as HTMLElement).innerText.split('\n')[0]));
  await list.getByRole('button', { name: 'Remove Downstairs' }).click();
  expect(await names()).not.toContain('Downstairs');
  await expect(section.getByText('Downstairs removed.')).toBeVisible();
  await section.getByRole('button', { name: /^Undo/ }).click();
  expect((await names())[1]).toBe('Downstairs');
});

test('with no sets the list is its empty state', async ({ page }) => {
  const section = light(page, 'set-list');
  await expect(section.getByText('No sets yet')).toHaveCount(1);
  await expect(section.getByRole('list')).toHaveCount(1);
});
