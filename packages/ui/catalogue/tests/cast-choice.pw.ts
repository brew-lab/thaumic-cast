/*
 * The choice beside Cast, and its hint (DESIGN.md C-castbar, A-tooltip): a press moves nothing,
 * however many rows the line above takes; the hint covers none of them, where the browser
 * places it and where the Tooltip has to; it shows on hover, on focus and on a press, and goes
 * again; and it is fixed while the cast starts. A running cast's words for it are never cut.
 */
import { expect, test, type Locator, type Page } from '@playwright/test';
import { box, finishAnimations, openSections, recordSaid, stopClock, untilReady } from './open';

const OPEN = '/?theme=light#cast-bar-choice';

/**
 * The bars with a choice, in one density.
 * @param page - The test's page
 * @param density - The density
 * @returns The specimen
 */
const bars = (page: Page, density = 'popup'): Locator =>
  page.locator(`#cast-bar-choice [data-scheme="light"] [data-density="${density}"]`);

/**
 * The parts of the bar whose Cast has a name.
 * @param at - What holds the bar
 * @param cast - Cast's name
 * @returns Cast, the choice, its hint, and the line above them
 */
function partsOf(
  at: Page | Locator,
  cast: string | RegExp,
): { cast: Locator; choice: Locator; hint: Locator; line: Locator } {
  const button = at.getByRole('button', { name: cast }).first();
  const bar = button.locator('xpath=../../..');
  return {
    cast: button,
    choice: bar.getByRole('button', { name: 'Low delay' }),
    hint: bar.locator('[role="tooltip"]', { hasText: 'Low delay' }),
    line: bar.locator('p > :first-child'),
  };
}

/**
 * Checks that a hint is drawn whole, over the words and not on them, and ends where the choice
 * ends.
 * @param parts - The bar's parts
 * @param parts.hint - The hint
 * @param parts.choice - The choice
 * @param over - What it has to be clear of
 */
async function standsOver(
  { hint, choice }: { hint: Locator; choice: Locator },
  over: Locator,
): Promise<void> {
  await expect(hint).toBeVisible();
  const [tip, words, button] = [await box(hint), await box(over), await box(choice)];
  expect(tip.y + tip.height).toBeLessThanOrEqual(words.y - 4);
  expect(Math.abs(tip.x + tip.width - (button.x + button.width))).toBeLessThan(1);
  // Nothing cuts it off or covers it: every corner of it is its own.
  const own = await hint.evaluate((el) => {
    const { left, right, top, bottom } = el.getBoundingClientRect();
    return [
      [left + 8, top + 8],
      [right - 8, top + 8],
      [left + 8, bottom - 8],
      [right - 8, bottom - 8],
    ].every(([x, y]) => el.contains(document.elementFromPoint(x, y)));
  });
  expect(own, 'the hint is drawn whole').toBe(true);
}

for (const density of ['popup', 'desktop']) {
  for (const [name, cast, rows] of [
    ['one row', 'Cast to 1 room', 1],
    ['a warning of three rows', 'Cast to 2 rooms', 3],
    ['one row, with Cancel', 'Cast to 3 rooms', 1],
  ] as const) {
    test(`a press on the choice moves nothing, under ${name}, in the ${density}`, async ({
      page,
    }) => {
      await openSections(page, OPEN);
      const parts = partsOf(bars(page, density), cast);
      await parts.choice.scrollIntoViewIfNeeded();
      const at = async (): Promise<number[]> => {
        const [button, choice, line] = [
          await box(parts.cast),
          await box(parts.choice),
          await box(parts.line),
        ];
        return [button, choice].flatMap(Object.values).concat(line.x, line.y, line.height);
      };
      const before = await at();
      expect(Math.round((await box(parts.line)).height / 16)).toBeGreaterThanOrEqual(rows);
      for (const on of ['false', 'true']) {
        await parts.choice.click();
        await expect(parts.choice).toHaveAttribute('aria-pressed', on);
        await finishAnimations(page);
        expect(await at()).toEqual(before);
        await standsOver(parts, parts.line);
      }
    });
  }
}

test('the two are one block: 2 px apart, as tall as each other, 44 wide in the popup', async ({
  page,
}) => {
  await openSections(page, OPEN);
  for (const [density, wide, tall] of [
    ['popup', 44, 36],
    ['desktop', 52, 44],
  ] as const) {
    const parts = partsOf(bars(page, density), 'Cast to 1 room');
    const [cast, choice] = [await box(parts.cast), await box(parts.choice)];
    expect([choice.width, choice.height, cast.height]).toEqual([wide, tall, tall]);
    expect(choice.x - (cast.x + cast.width)).toBeCloseTo(2, 1);
    // Cancel is a square as tall as Cast, 8 px before it.
    const bar = partsOf(bars(page, density), 'Cast to 3 rooms');
    const cancel = await box(bars(page, density).getByRole('button', { name: 'Cancel' }));
    expect([cancel.width, cancel.height]).toEqual([tall, tall]);
    expect((await box(bar.cast)).x - (cancel.x + cancel.width)).toBeCloseTo(8, 1);
  }
});

test('the hint covers neither a failure nor the line under it', async ({ page }) => {
  await openSections(page, OPEN);
  const parts = partsOf(bars(page), 'Cast to 5 rooms');
  await parts.choice.click();
  await standsOver(parts, bars(page).getByText('The cast did not start'));
});

test('the hint shows on hover, and goes as the pointer leaves', async ({ page }) => {
  await openSections(page, OPEN);
  const { choice, hint, line } = partsOf(bars(page), 'Cast to 1 room');
  await choice.hover();
  await expect(hint).toHaveText('Low delay onBest for video. Music may cut out.');
  await standsOver({ hint, choice }, line);
  await line.hover();
  await expect(hint).toBeHidden();
});

test('a press shows the hint at once, with the new state', async ({ page }) => {
  await openSections(page, OPEN);
  // With the clock stopped the delay of a hover never ends.
  await stopClock(page);
  const { choice, hint } = partsOf(bars(page), 'Cast to 1 room');
  await choice.hover();
  await expect(hint).toBeHidden();
  await choice.click();
  await expect(hint).toBeVisible();
  await expect(hint).toHaveText('Low delay offTurn it on for video.');
  await choice.click();
  await expect(hint).toHaveText('Low delay onBest for video. Music may cut out.');
});

test('the hint shows at once on keyboard focus, and goes on Esc and on blur', async ({ page }) => {
  await openSections(page, OPEN);
  await stopClock(page);
  const { cast, choice, hint } = partsOf(bars(page), 'Cast to 1 room');
  await cast.focus();
  await choice.focus();
  await expect(hint).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(hint).toBeHidden();
  await page.keyboard.press('Space');
  await expect(hint).toHaveText('Low delay offTurn it on for video.');
  await expect(hint).toBeVisible();
  await cast.focus();
  await expect(hint).toBeHidden();
});

test('a screen reader hears the choice and what it is for, each once', async ({ page }) => {
  await openSections(page, OPEN);
  const { cast, choice } = partsOf(bars(page), 'Cast to 1 room');
  await expect(cast).toHaveAccessibleDescription('Plays in Living Room with low delay.');
  await expect(choice).toHaveAccessibleName('Low delay');
  await expect(choice).toHaveAccessibleDescription('Best for video. Music may cut out.');
  await choice.click();
  await expect(cast).toHaveAccessibleDescription('Plays in Living Room.');
  await expect(choice).toHaveAccessibleName('Low delay');
  await expect(choice).toHaveAccessibleDescription('Turn it on for video.');
});

test('a press on the choice does not say the line again, and what others do is said', async ({
  page,
}) => {
  await page.goto('/?theme=light&frame=desktop&view=server&bar=low-delay');
  await untilReady(page);
  const { cast, choice, line } = partsOf(page, 'Cast to 2 rooms');
  await expect(cast).toBeVisible();
  const said = page.locator('[role="status"]').first();
  const heard = await recordSaid(page);
  await choice.click();
  await expect(line).toHaveText('Plays in Kitchen and Study.');
  await page.waitForTimeout(500);
  await cast.click();
  await expect(line).toHaveText(/starts again/);
  await expect(said).toHaveText(/starts again/);
  expect(await heard.jsonValue()).toEqual([await line.textContent()]);
});

/*
 * Windows scales its screens by 125 %, 150 % and 175 %, where a border is cut down to whole
 * pixels of the screen and a length is not. So the browser is started at that scale: a page's
 * emulated deviceScaleFactor leaves the border at 1px, and so hides what it does.
 */
for (const scale of [1.25, 1.5, 1.75]) {
  test(`at ${scale * 100} % the choice is drawn exactly as tall as Cast`, async ({
    playwright,
    browserName,
  }) => {
    test.skip(browserName !== 'chromium', 'only Chromium can be started at a scale');
    const browser = await playwright.chromium.launch({
      args: [`--force-device-scale-factor=${scale}`],
    });
    try {
      const page = await browser.newPage({ viewport: null, deviceScaleFactor: undefined });
      await openSections(page, OPEN);
      expect(await page.evaluate(() => devicePixelRatio)).toBe(scale);
      for (const density of ['popup', 'desktop']) {
        const { cast, choice } = partsOf(bars(page, density), 'Cast to 1 room');
        // On, it has Cast's own fill.
        await expect(choice).toHaveAttribute('aria-pressed', 'true');
        // Away from the window's edges, which would cut the strips off.
        await cast.evaluate((el) => el.scrollIntoView({ block: 'center' }));
        const [a, b] = [await box(cast), await box(choice)];
        // A strip down the plain fill of each, from above it to below it. The same rows drawn
        // in the same colour are the same picture.
        const strip = (x: number): Promise<Buffer> =>
          page.screenshot({
            clip: { x: Math.round(x), y: Math.floor(a.y) - 4, width: 4, height: a.height + 8 },
          });
        const drawn = await strip(a.x + 16);
        expect(drawn.equals(await strip(b.x + 8)), density).toBe(true);
      }
    } finally {
      await browser.close();
    }
  });
}

test('while the cast starts the choice keeps its look and its state', async ({ page }) => {
  await openSections(page, OPEN);
  const off = bars(page).getByRole('button', { name: 'Low delay', pressed: false }).first();
  const starting = partsOf(bars(page), 'Starting…').choice;
  const look = (el: Locator): Promise<string[]> =>
    el.evaluate((button) => {
      const { backgroundColor, color, width } = getComputedStyle(button);
      const { fillOpacity, opacity } = getComputedStyle(button.querySelector('svg')!);
      return [backgroundColor, color, width, fillOpacity, opacity];
    });
  expect(await look(starting)).toEqual(await look(off));
  await expect(starting).toHaveAttribute('aria-disabled', 'true');
  await starting.click({ force: true });
  await expect(starting).toHaveAttribute('aria-pressed', 'false');
});

test('with nothing chosen the choice is as grey as Cast, and keeps its bolt', async ({ page }) => {
  await openSections(page, OPEN);
  const all = bars(page).getByRole('button', { name: 'Low delay', disabled: true });
  const fills = await all.evaluateAll((els) =>
    els
      .filter((el) => el.matches(':disabled'))
      .map((el) => {
        const cast = getComputedStyle(el.parentElement!.previousElementSibling!);
        return {
          asCast: getComputedStyle(el).backgroundColor === cast.backgroundColor,
          solid: getComputedStyle(el.querySelector('svg')!).fillOpacity,
        };
      }),
  );
  expect(fills).toEqual([
    { asCast: true, solid: '1' },
    { asCast: true, solid: '0' },
  ]);
});

test.describe('under touch', () => {
  test.use({ hasTouch: true });

  test('a tap shows the hint, which stays until the next touch elsewhere', async ({ page }) => {
    await openSections(page, OPEN);
    const { choice, hint, line } = partsOf(bars(page), 'Cast to 1 room');
    await choice.tap();
    await expect(hint).toHaveText('Low delay offTurn it on for video.');
    await page.waitForTimeout(400);
    await expect(hint).toBeVisible();
    await line.tap();
    await expect(hint).toBeHidden();
  });
});

/* The window of the desktop app, in each of the ways a browser can place the hint. */
for (const [name, floor, popover] of [
  ['placed by the browser', '', true],
  ['placed by the Tooltip', '&floor=1', true],
  ['with no top layer', '&floor=1', false],
] as const) {
  test(`in a window the hint stands over the line, ${name}`, async ({ page }) => {
    if (!popover) {
      await page.addInitScript(() => {
        delete (HTMLElement.prototype as Partial<HTMLElement>).showPopover;
      });
    }
    await page.setViewportSize({ width: 560, height: 480 });
    await page.goto(`/?theme=light&frame=desktop&view=server&long=1&bar=low-delay${floor}`);
    await untilReady(page);
    const cast = page.getByRole('button', { name: 'Cast to 2 rooms' });
    const choice = page.getByRole('button', { name: 'Low delay' });
    const line = page.locator('[data-bar-room] p > :first-child').last();
    const hint = page.locator('[role="tooltip"]', { hasText: 'Low delay' });
    await expect(cast).toBeVisible();
    if (!popover) {
      // The floor's own engine cuts off all that leaves the bar.
      await page.addStyleTag({
        content: '[data-bar-room] > :last-child { contain: layout paint }',
      });
    }
    for (const words of [/^Plays in/, /starts again/]) {
      await expect(line).toHaveText(words);
      await choice.click();
      await standsOver({ hint, choice }, line);
      // As wide as its words, or as it may be: not squeezed beside the window's edge.
      expect((await box(hint)).width).toBeGreaterThan(120);
      await cast.click();
    }
  });
}

test('a running cast with low delay has its bolt where the live dot is', async ({ page }) => {
  await openSections(page, '/?theme=light#cast-tile');
  for (const density of ['popup', 'desktop']) {
    const tiles = page.locator(
      `#cast-tile [data-scheme="light"] [data-specimen="low-delay-${density}"]`,
    );
    const bolts = tiles.getByRole('img', { name: 'Low delay', exact: true });
    await expect(bolts).toHaveCount(5);
    const read = await tiles.evaluate((el) => {
      const probe = el.appendChild(document.createElement('i'));
      probe.style.color = 'var(--live-lamp)';
      const lamp = getComputedStyle(probe).color;
      probe.remove();
      return [...el.querySelectorAll('[class*="subtitle-text"]')].map((rooms) => {
        const line = rooms.parentElement!;
        const bolt = line.querySelector('[role="img"]');
        return {
          lit: bolt && getComputedStyle(bolt).color === lamp,
          marks: line.childElementCount - 1,
          roomsAt: Math.round(rooms.getBoundingClientRect().x - line.getBoundingClientRect().x),
        };
      });
    });
    // The last is an ordinary cast, with the live dot: every cast's rooms start at one place.
    const at = read.at(-1)!.roomsAt;
    expect(read).toEqual(
      [true, true, false, true, false, null].map((lit) => ({ lit, marks: 1, roomsAt: at })),
    );
    await expect(tiles.getByRole('button', { name: /^Drone title/ })).toHaveAccessibleName(
      /Low delay.*Kitchen \+ Patio \+ Study/,
    );
  }
});
