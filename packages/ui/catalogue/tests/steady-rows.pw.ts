/*
 * The picker's rows hold still (DESIGN.md M-roomrow): what other people do with the speakers
 * changes a row's words and nothing else. The live list in the RoomRow section is taken through
 * every step, with the rooms chosen one way and then the other, in both densities and at three
 * text sizes, and every row, name and status is measured against the first reading.
 *
 * The line above Cast holds still with them (C-castbar): two live popups are taken through what
 * others do, one that scrolls, with its list at its end, and one that fits.
 */
import { expect, test, type Locator } from '@playwright/test';
import { openSections } from './open';

/** Where a part of the list starts, from the list's own corner. */
type Place = [x: number, y: number];

/** One row of the list. */
interface Row {
  /** The room's name. */
  name: string;
  /** Where the row, its name and its status's place start. */
  at: { row: Place; name: Place; status: Place };
  /** The row's height. */
  height: number;
  /** The name does not fit its three lines. */
  cut: boolean;
  /** Something in the row runs past it. */
  over: boolean;
}

/**
 * Measures the list as it is drawn now.
 * @param list - The list
 * @returns Its rows
 */
const measure = (list: Locator): Promise<Row[]> =>
  list.evaluate((el) => {
    const corner = el.getBoundingClientRect();
    const at = (part: Element): [number, number] => {
      const box = part.getBoundingClientRect();
      return [box.left - corner.left, box.top - corner.top];
    };
    return [...el.querySelectorAll('[data-room]')].map((row) => {
      const name = row.querySelector('[class*="_name_"]')!;
      const status = row.querySelector('[class*="_status_"]')!;
      // The status cuts its own words, so only its place counts.
      const parts = [...row.querySelectorAll('*')].filter((part) => part.parentElement !== status);
      const { left, right, height } = row.getBoundingClientRect();
      return {
        name: name.textContent ?? '',
        at: { row: at(row), name: at(name), status: at(status) },
        height,
        cut: name.scrollHeight > name.clientHeight + 1,
        over:
          row.scrollWidth > row.clientWidth + 1 ||
          parts.some((part) => {
            const box = part.getBoundingClientRect();
            return box.left < left - 0.5 || box.right > right + 0.5;
          }),
      };
    });
  });

/** The live list's steps (`LIVE_STEPS` in sections/popup.tsx), and back to the first. */
const STEPS = [
  'all quiet',
  'one in use',
  'a group plays',
  'turned up',
  'two cast to',
  'levels not known',
  'all quiet',
];

test.beforeEach(async ({ page }) => {
  await openSections(page, '/?theme=light#room-row-pick');
});

// The popup is 22rem wide, so its list widens with the text. A window does not, so the
// desktop's list is held at what a narrow window leaves it.
for (const { density, width, height } of [
  { density: 'popup', width: 'auto', height: 40 },
  { density: 'desktop', width: '328px', height: 44 },
]) {
  for (const text of [1, 1.3, 2]) {
    test(`nothing moves in the ${density}'s list, with text at ${text}x`, async ({ page }) => {
      const live = page
        .locator('#room-row-pick [data-scheme="light"] [data-specimen="live-rows"]')
        .nth(density === 'popup' ? 0 : 1);
      const list = live.locator('.pick-list');
      await page.evaluate((scale) => {
        document.documentElement.style.fontSize = `${scale * 100}%`;
      }, text);
      await list.evaluate((el, size) => {
        el.style.inlineSize = size;
      }, width);

      const first = await measure(list);
      expect(first).toHaveLength(6);
      if (text === 1) expect(first.map((row) => row.height)).toEqual(first.map(() => height));
      // Every status starts in one column.
      expect(new Set(first.map((row) => row.at.status[0])).size).toBe(1);
      // Large text in a narrow window may cut a very long name, never an ordinary one.
      expect(first.filter((row) => row.cut && row.name.length < 25)).toEqual([]);
      const still = first.map((row) => ({ ...row, over: false }));

      for (const chosen of ['some rooms chosen', 'the others chosen']) {
        for (const [i, step] of STEPS.entries()) {
          if (i > 0) await live.getByRole('button', { name: 'Next' }).click();
          await expect(live).toHaveAttribute('data-step', step);
          expect(await measure(list), `${step}, ${chosen}`).toEqual(still);
        }
        for (const box of await list.getByRole('checkbox').all()) await box.click();
      }
    });
  }
}

/**
 * Where a popup's rooms, its Cast and its own end are, from its top.
 * @param popup - The popup's frame
 * @returns The places
 */
const places = (popup: Locator): Promise<number[]> =>
  popup.evaluate((el) => {
    const top = el.getBoundingClientRect().top;
    const parts = [...el.querySelectorAll('[data-room], [data-sticky-bar] button')];
    return [
      ...parts.map((part) => part.getBoundingClientRect().top - top),
      el.getBoundingClientRect().height,
    ];
  });

/**
 * How far things moved, in whole pixels.
 * @param from - Where they were
 * @param to - Where they are
 * @returns The distance of each
 */
const moved = (from: number[], to: number[]): number[] =>
  from.map((place, i) => Math.abs(Math.round(to[i] - place)));

for (const [name, rooms] of [
  ['live-long', 7],
  ['live-short', 2],
] as const) {
  test(`what the line above Cast says moves neither the rooms nor Cast (${name})`, async ({
    page,
  }) => {
    const popup = page.locator(`#popup-shell [data-scheme="light"] [data-frame="${name}"]`);
    const next = page
      .locator('#popup-shell [data-scheme="light"]')
      .getByRole('button', { name: `Next: ${name}`, exact: true });
    const shell = popup.locator('[data-scroller]');
    const line = popup.locator('[data-sticky-bar] p > :first-child');
    const toEnd = (): Promise<number> =>
      shell.evaluate((el) => {
        el.scrollTop = el.scrollHeight;
        return el.scrollTop;
      });
    expect((await toEnd()) > 0).toBe(name === 'live-long');
    let still = await places(popup);
    const none = still.map(() => 0);
    expect(none).toHaveLength(rooms + 2);
    for (let step = 1; step <= 6; step++) {
      const before = await line.textContent();
      await next.click();
      await expect(line).not.toHaveText(before!);
      expect(moved(still, await places(popup)), `step ${step}`).toEqual(none);
      // The end is further down once the line has had a third row; from there it holds too.
      await toEnd();
      if (step === 2) still = await places(popup);
      expect(moved(still, await places(popup)), `step ${step}, at the end`).toEqual(none);
    }
  });
}

test('the start-level slider of a room low in the list opens above the bar', async ({ page }) => {
  const popup = page.locator('#popup-shell [data-scheme="light"] [data-frame="live-long"]');
  await popup.locator('[data-scroller]').evaluate((el) => {
    el.scrollTop = 0;
  });
  await popup.getByRole('button', { name: 'Study start level' }).focus();
  await page.keyboard.press('Enter');
  const slider = popup.getByRole('slider', { name: 'Study start level' });
  const ends = await slider.evaluate((el) => [
    el.getBoundingClientRect().bottom,
    el.closest('[data-scroller]')!.querySelector('[data-sticky-bar]')!.getBoundingClientRect().top,
  ]);
  expect(ends[0]).toBeLessThanOrEqual(ends[1]);
});
