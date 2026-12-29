/*
 * The picker's rows hold still (DESIGN.md M-roomrow): what other people do with the speakers
 * changes a row's words and nothing else. The live list in the RoomRow section is taken through
 * every step, with the rooms chosen one way and then the other, in both densities and at three
 * text sizes, and every row, name and status is measured against the first reading.
 *
 * However many rows the line above Cast takes, they and Cast stay where they are (L-bar): two
 * live popups are taken through what others do, one that scrolls, with its list at its end, and
 * one that fits; and so is a desktop window.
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
    browserName,
  }) => {
    // The popup is the extension's, in Chromium; WebKit has no calc-size to hold a short one.
    test.skip(name === 'live-short' && browserName === 'webkit');
    const popup = page.locator(`#popup-shell [data-scheme="light"] [data-frame="${name}"]`);
    const next = page
      .locator('#popup-shell [data-scheme="light"]')
      .getByRole('button', { name: `Next: ${name}`, exact: true });
    const shell = popup.locator('[data-scroller]');
    const words = popup.locator('[data-sticky-bar] p > :first-child');
    /**
     * Scrolls to the end.
     * @returns How far that is
     */
    const toEnd = (): Promise<number> =>
      shell.evaluate((el) => {
        el.scrollTop = el.scrollHeight;
        return el.scrollTop;
      });
    /**
     * Reads the words and the bar as they are drawn.
     * @returns How many rows the words take, whether the bar holds them all, and how much of
     * the last card is under it
     */
    const drawn = (): Promise<{ rows: number; held: boolean; under: number }> =>
      words.evaluate((el) => {
        const box = el.getBoundingClientRect();
        const bar = el.closest('[data-sticky-bar]')!.getBoundingClientRect();
        const card = el.closest('[data-scroller]')!.querySelector('main')!.lastElementChild!;
        return {
          rows: Math.round(box.height / parseFloat(getComputedStyle(el).lineHeight)),
          held: Math.abs(box.top - bar.top - 8) < 0.5,
          under: Math.round(card.getBoundingClientRect().bottom - bar.top),
        };
      });
    const end = await toEnd();
    expect(end > 0).toBe(name === 'live-long');
    const still = await places(popup);
    const none = still.map(() => 0);
    expect(none).toHaveLength(rooms + 2);
    const seen: number[] = [];
    for (let step = 1; step <= 6; step++) {
      const before = await words.textContent();
      await next.click();
      await expect(words).not.toHaveText(before!);
      expect(moved(still, await places(popup)), `step ${step}`).toEqual(none);
      const { rows, held } = await drawn();
      expect(held, `the bar holds its ${rows} rows, step ${step}`).toBe(true);
      seen.push(rows);
    }
    expect(seen).toEqual(name === 'live-long' ? [1, 3, 1, 1, 3, 1] : [1, 2, 1, 1, 2, 1]);

    // What the words rise over can be scrolled clear of them, and stays there as they go.
    await next.click();
    await next.click();
    const over = (seen[1] - 1) * 16;
    expect(await toEnd()).toBeCloseTo(end + over, 0);
    expect((await drawn()).under).toBeLessThanOrEqual(0);
    const clear = await places(popup);
    await next.click();
    expect(await words.textContent()).toMatch(/^Plays in/);
    expect(moved(clear, await places(popup)), 'scrolled clear').toEqual(none);
    // Out of view, that room is given back.
    await shell.evaluate((el) => (el.scrollTop = 0));
    await next.click();
    expect(await toEnd()).toBeCloseTo(end, 0);

    // A tab that casts has no bar, and nothing of the bar's stays behind: not a popup cut short
    // by its words, nor room to scroll for them.
    await next.click();
    await toEnd();
    await popup.locator('[data-sticky-bar] button').last().click();
    await expect(popup.locator('[data-sticky-bar]')).toHaveCount(0);
    const left = await shell.evaluate((el) => ({
      set: [el.style.getPropertyValue('--bar-over'), el.style.getPropertyValue('--bar-reach')],
      short: Math.max(0, Math.min(600, el.scrollHeight) - el.clientHeight),
    }));
    expect(left).toEqual({ set: ['', ''], short: 0 });
  });
}

test("the desktop's bar holds its words as a Toast above them goes", async ({ page }) => {
  await page.setViewportSize({ width: 560, height: 480 });
  await page.goto('/?theme=light&frame=desktop&view=server&long=1&bar=1&toast=1');
  const bar = page.locator('[data-bar-room] > :last-child');
  const words = bar.locator('p > :first-child');
  /**
   * Reads the words and the bar as they are drawn.
   * @returns How far above the words the bar starts, and how far it rises over the page
   */
  const drawn = (): Promise<[number, string]> =>
    words.evaluate((el) => {
      const shell = el.closest<HTMLElement>('[data-bar-room]')!;
      const top = shell.lastElementChild!.getBoundingClientRect().top;
      return [
        Math.round(el.getBoundingClientRect().top - top),
        shell.style.getPropertyValue('--bar-over'),
      ];
    });
  const [gap] = await drawn();
  await bar.getByRole('button', { name: 'Cast to 2 rooms' }).click();
  await expect(words).toContainText('starts again');
  await expect.poll(drawn).toEqual([gap, '0px']);
  await page.getByRole('button', { name: 'Dismiss' }).click();
  await expect.poll(async () => parseFloat((await drawn())[1])).toBeGreaterThan(10);
  expect((await drawn())[0]).toBe(gap);
});

for (const text of [1, 2]) {
  test(`what the line above Cast says moves nothing in the desktop's window, with text at ${text}x`, async ({
    page,
  }) => {
    await page.setViewportSize({ width: 560, height: 480 });
    await page.goto('/?theme=light&frame=desktop&view=server&long=1&bar=1');
    await page.evaluate((scale) => {
      document.documentElement.style.fontSize = `${scale * 100}%`;
    }, text);
    const main = page.locator('main');
    const cast = page.getByRole('button', { name: 'Cast to 2 rooms' });
    await expect(cast).toBeVisible();
    // Larger text may take the rail from wide to narrow, which slides.
    await page.evaluate(() => Promise.all(document.getAnimations().map((each) => each.finished)));
    const spots = (): Promise<number[]> =>
      main.evaluate((el) => [
        el.getBoundingClientRect().height,
        el.querySelector('h1')!.getBoundingClientRect().top,
        [...document.querySelectorAll('[data-bar-room] button')].at(-1)!.getBoundingClientRect()
          .top,
      ]);
    const toEnd = (): Promise<number> =>
      main.evaluate((el) => {
        el.scrollTop = el.scrollHeight;
        return el.scrollTop;
      });
    /**
     * Reads the words and the bar as they are drawn.
     * @returns How many rows the words take, and how far above them the bar starts
     */
    const rows = (): Promise<[number, number]> =>
      page
        .locator('p > :first-child', { hasText: 'Kitchen' })
        .last()
        .evaluate((el) => {
          const box = el.getBoundingClientRect();
          const bar = el.closest('[data-bar-room]')!.lastElementChild!.getBoundingClientRect();
          return [
            Math.round(box.height / parseFloat(getComputedStyle(el).lineHeight)),
            Math.round(box.top - bar.top),
          ];
        });
    const end = await toEnd();
    const still = await spots();
    const [one, gap] = await rows();
    for (const more of [true, false, true]) {
      await cast.click();
      await expect.poll(async () => (await rows())[0] > one).toBe(more);
      expect((await rows())[1], 'the bar holds the words').toBe(gap);
      expect(moved(still, await spots())).toEqual([0, 0, 0]);
    }
    // What they rise over can be scrolled clear of them, and stays there as they go.
    expect(await toEnd()).toBeGreaterThan(end + 10);
    const clear = await spots();
    await cast.click();
    await expect.poll(async () => (await rows())[0]).toBe(one);
    expect(moved(clear, await spots())).toEqual([0, 0, 0]);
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
