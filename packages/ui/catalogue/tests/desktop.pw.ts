/*
 * The desktop's parts on their own (`?frame=…`, the pages the desktop sections draw in
 * iframes), in Chromium and WebKit. Dialog: focus starts on Cancel, Esc and Close cancel and
 * give focus back to the opener but wait while the confirm runs, the confirm is busy and closes
 * it, a failed confirm keeps it open, and the actions stack under a 25rem dialog.
 */
import { expect, test, type Page } from '@playwright/test';
import { stopClock } from './open';

/**
 * Opens a frame alone at a window size.
 * @param page - The page
 * @param query - The frame and its query
 * @param width - The window's width
 * @param height - The window's height
 */
async function open(page: Page, query: string, width = 840, height = 640): Promise<void> {
  await page.setViewportSize({ width, height });
  await page.goto(`/?frame=${query}&theme=light`);
  await expect(page.locator('html[data-ready]')).toHaveCount(1);
}

/**
 * The accessible name of the focused element.
 * @param page - The page
 * @returns Its words
 */
const focused = (page: Page) =>
  page.evaluate(() => {
    const a = document.activeElement as HTMLElement | null;
    return (a?.getAttribute('aria-label') || a?.innerText || '').trim();
  });

test('the Dialog opens on Cancel, and Esc gives focus back to its opener', async ({ page }) => {
  await open(page, 'dialog');
  const opener = page.getByRole('button', { name: 'Stop all casts' });
  await opener.focus();
  await page.keyboard.press('Enter');
  const dialog = page.getByRole('dialog', { name: 'Stop all casts' });
  await expect(dialog).toBeVisible();
  await expect(dialog).toHaveAccessibleDescription(/Stops every cast/);
  expect(await focused(page)).toBe('Cancel');
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
  expect(await focused(page)).toBe('Stop all casts');
});

test('Close and Cancel cancel; the page behind is inert while it is open', async ({ page }) => {
  await open(page, 'dialog');
  const opener = page.getByRole('button', { name: 'Stop all casts' });
  await opener.click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'Close' }).click();
  await expect(dialog).toBeHidden();
  await opener.click();
  // Tab stays inside a modal dialog.
  for (let i = 0; i < 4; i++) await page.keyboard.press('Tab');
  expect(await page.evaluate(() => Boolean(document.activeElement?.closest('dialog')))).toBe(true);
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.locator('[data-stopped]')).toHaveCount(0);
});

test('the confirm is busy, then closes the Dialog', async ({ page }) => {
  await open(page, 'dialog');
  await stopClock(page);
  await page.getByRole('button', { name: 'Stop all casts' }).click();
  const stop = page.getByRole('dialog').getByRole('button', { name: 'Stop', exact: true });
  await stop.click();
  await expect(stop).toHaveAttribute('aria-busy', 'true');
  await page.clock.runFor(1000);
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.locator('[data-stopped]')).toHaveText('Stopped 1 times.');
});

test('a failed confirm keeps the Dialog open and says so', async ({ page }) => {
  await open(page, 'dialog&fail=1');
  await page.getByRole('button', { name: 'Stop all casts' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'Stop', exact: true }).click();
  await expect(dialog.getByRole('button', { name: 'Try again' })).toBeVisible();
  await expect(dialog).toBeVisible();
});

test('Esc waits while the confirm runs, so a failure still shows', async ({ page }) => {
  await open(page, 'dialog&fail=1');
  // The confirm runs until the clock moves, so both cancels land while it does.
  await stopClock(page);
  await page.getByRole('button', { name: 'Stop all casts' }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('button', { name: 'Stop', exact: true }).click();
  await page.keyboard.press('Escape');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await expect(dialog).toBeVisible();
  await page.clock.runFor(1000);
  await expect(dialog.getByRole('button', { name: 'Try again' })).toBeVisible();
  await expect(dialog).toBeVisible();
  // Once it has settled, Esc cancels again.
  await page.keyboard.press('Escape');
  await expect(dialog).toBeHidden();
});

for (const [width, stacked] of [
  [600, false],
  [360, true],
] as const) {
  test(`the actions ${stacked ? 'stack' : 'share a row'} in a ${width} px window`, async ({
    page,
  }) => {
    await open(page, 'dialog&open=1', width, 480);
    const boxes = await page.evaluate(() =>
      [...document.querySelectorAll('dialog button')]
        .slice(-2)
        .map((b) => b.getBoundingClientRect())
        .map((r) => ({ top: Math.round(r.top), left: Math.round(r.left), w: r.width })),
    );
    const [cancel, confirm] = boxes;
    if (stacked) {
      expect(confirm.top).toBeGreaterThan(cancel.top);
      expect(Math.abs(confirm.w - cancel.w)).toBeLessThanOrEqual(1);
    } else {
      expect(confirm.top).toBe(cancel.top);
      expect(confirm.left).toBeGreaterThan(cancel.left);
    }
  });
}

/**
 * The scroll containers drawn on the page.
 * @param page - The page
 * @returns Their tag names
 */
const scrollers = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll('body *')]
      .filter((e) => e.getClientRects().length > 0)
      .filter((e) => /(auto|scroll)/.test(getComputedStyle(e).overflowY))
      .map((e) => e.tagName.toLowerCase()),
  );

/**
 * The desktop window's layout: its scrollers, the rail, main and the toast row.
 * @param page - The page
 * @returns The facts
 */
const shell = async (page: Page) => ({
  scrollers: await scrollers(page),
  ...(await page.evaluate(() => {
    const row = document.querySelector('[data-toast-row]')!;
    const main = document.querySelector('main')!;
    return {
      documentScrolls: document.documentElement.scrollHeight > innerHeight,
      rail: Math.round(document.querySelector('[data-rail]')!.getBoundingClientRect().width),
      row: row.getBoundingClientRect().height,
      rowInMain: main.contains(row),
      mainBottom: main.getBoundingClientRect().bottom,
      rowTop: row.getBoundingClientRect().top,
    };
  })),
});

for (const [width, rail] of [
  [600, 72],
  [840, 216],
] as const) {
  test(`the DesktopShell has one scroller and a ${rail} px rail at ${width} px`, async ({
    page,
  }) => {
    await open(page, 'desktop&view=server&long=1', width, 640);
    const f = await shell(page);
    expect(f.scrollers).toEqual(['main']);
    expect(f.documentScrolls).toBe(false);
    expect(f.rail).toBe(rail);
    expect(f.row).toBe(0);
  });
}

test('a Toast sits in the row under main, outside the scroller, and never over focus', async ({
  page,
}) => {
  await open(page, 'desktop&view=server&long=1&toast=1', 840, 640);
  const f = await shell(page);
  expect(f.rowInMain).toBe(false);
  expect(f.row).toBeGreaterThan(0);
  expect(f.rowTop).toBeGreaterThanOrEqual(f.mainBottom - 0.5);
  // Tab to the last control in main: it scrolls into view above the row, not under it.
  const last = page.locator('main button').last();
  await last.focus();
  const box = await last.boundingBox();
  expect(box!.y + box!.height).toBeLessThanOrEqual(f.rowTop + 0.5);
  await page.getByRole('button', { name: 'Dismiss' }).click();
  expect((await shell(page)).row).toBe(0);
});

for (const width of [480, 840, 1280]) {
  test(`the bar and a Toast share the cards' edges at ${width} px, outside the scroller`, async ({
    page,
  }) => {
    await open(page, 'desktop&view=server&long=1&toast=1&bar=1', width, 640);
    const f = await shell(page);
    expect(f.scrollers).toEqual(['main']);
    expect(f.documentScrolls).toBe(false);
    expect(f.rowTop).toBeGreaterThanOrEqual(f.mainBottom - 0.5);
    const edges = await page.evaluate(() => {
      const of = (el: Element) => {
        const r = el.getBoundingClientRect();
        return [r.left, r.right];
      };
      const cast = [...document.querySelectorAll('button')].find((b) =>
        b.innerText.includes('Cast to 2 rooms'),
      )!;
      const card = document.querySelector('main section')!;
      const toast = document.querySelector('[data-toast-row] > * > * > *')!;
      return { card: of(card), toast: of(toast), cast: of(cast) };
    });
    for (const i of [0, 1]) {
      expect(Math.abs(edges.toast[i] - edges.card[i])).toBeLessThanOrEqual(0.5);
      expect(Math.abs(edges.cast[i] - edges.card[i])).toBeLessThanOrEqual(0.5);
    }
  });
}

test("Not found's title is the page heading and its action a link", async ({ page }) => {
  await open(page, 'desktop&view=notfound', 600, 360);
  await expect(page.getByRole('heading', { level: 1 })).toHaveText('There is no page here');
  await expect(page.getByRole('link', { name: 'Back to Rooms' })).toBeVisible();
});

test('the full Wizard is not a modal, and its footer is one line with Back from step 2', async ({
  page,
}) => {
  await open(page, 'wizard&step=0', 600, 560);
  await expect(page.locator('[role="dialog"]')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Back' })).toHaveCount(0);
  await page.getByRole('button', { name: 'Carry on' }).click();
  const rows = await page.evaluate(() =>
    ['Skip the formalities', 'Back', 'Carry on'].map((name) => {
      const b = [...document.querySelectorAll('button')].find((e) => e.innerText.trim() === name);
      const r = b!.getBoundingClientRect();
      return Math.round(r.top + r.height / 2);
    }),
  );
  expect(new Set(rows).size).toBe(1);
  expect(await scrollers(page)).toEqual(['main']);
});

/**
 * Where the full Wizard's footer sits: Carry on's end, the column's end padding, the rule's
 * top, the window, and whether main scrolls.
 * @param page - The page
 * @returns The footer's geometry
 */
const wizardFoot = (page: Page) =>
  page.evaluate(() => {
    const next = [...document.querySelectorAll('button')].find((b) =>
      /^(Carry on|That'll do)$/.test(b.innerText.trim()),
    )!;
    const main = document.querySelector('main')!;
    const column = main.firstElementChild!;
    return {
      bottom: next.getBoundingClientRect().bottom,
      pad: parseFloat(getComputedStyle(column).paddingBlockEnd),
      foot: [...main.querySelectorAll('hr, [role="separator"]')].at(-1)!.getBoundingClientRect()
        .top,
      vh: innerHeight,
      scrolls: main.scrollHeight > main.clientHeight,
    };
  });

for (const [width, height] of [
  [600, 560],
  [840, 640],
  [1280, 900],
] as const) {
  test(`the full Wizard's footer sits at the window's end on every step at ${width}×${height}`, async ({
    page,
  }) => {
    await open(page, 'wizard&step=0', width, height);
    const where: number[] = [];
    for (let step = 0; step < 3; step++) {
      const f = await wizardFoot(page);
      expect(f.scrolls).toBe(false);
      expect(Math.abs(f.bottom - (f.vh - f.pad))).toBeLessThanOrEqual(1);
      where.push(Math.round(f.bottom));
      if (step < 2) await page.getByRole('button', { name: 'Carry on' }).click();
    }
    expect(new Set(where).size).toBe(1);
  });
}

test("a step taller than the window scrolls above the full Wizard's footer, never under it", async ({
  page,
}) => {
  await open(page, 'wizard&step=0&long=1', 600, 400);
  const top = await wizardFoot(page);
  expect(top.scrolls).toBe(true);
  // Pinned in the same place as on a short step.
  expect(Math.abs(top.bottom - (top.vh - top.pad))).toBeLessThanOrEqual(1);
  await page.evaluate(() => {
    const main = document.querySelector('main')!;
    main.scrollTop = main.scrollHeight;
  });
  const end = await wizardFoot(page);
  expect(Math.abs(end.bottom - (end.vh - end.pad))).toBeLessThanOrEqual(1);
  // At the end of the scroll, the step's last paragraph ends above the footer.
  const last = await page.evaluate(
    () => [...document.querySelectorAll('main p')].at(-1)!.getBoundingClientRect().bottom,
  );
  expect(last).toBeLessThanOrEqual(end.foot + 0.5);
});

test('a step opens at its top with its title focused, also when a click focuses nothing', async ({
  page,
}) => {
  await open(page, 'wizard&step=0&long=1', 600, 300);
  const title = page.getByRole('heading', { level: 2 });
  // The wizard has only just opened: focus is left where it is.
  await expect(title).not.toBeFocused();
  const top = (await title.boundingBox())!.y;
  for (const name of ['Carry on', 'Carry on', 'Back', 'Back']) {
    const before = await title.innerText();
    await page.evaluate((label) => {
      const main = document.querySelector('main')!;
      main.scrollTop = main.scrollHeight;
      // As WebKit on macOS does it: the click leaves focus on the page's body.
      (document.activeElement as HTMLElement).blur();
      [...document.querySelectorAll('button')].find((b) => b.innerText.trim() === label)!.click();
    }, name);
    await expect(title).not.toHaveText(before);
    await expect(title).toBeFocused();
    expect((await title.boundingBox())!.y).toBeCloseTo(top, 0);
  }
});
