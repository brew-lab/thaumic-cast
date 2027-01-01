/*
 * The desktop's WebKit floor (DESIGN.md §10, the floors), drawn by the catalogue's floor mode
 * (`?floor=1`, catalogue/floor.ts): the features the floor lacks are taken away, so the
 * fallbacks are what renders. It runs in both projects; the WebKit project is the one that
 * stands for macOS 12 to 14. With DS_SCREENSHOTS=1 it also takes one picture per section
 * under `floor-<section>.png`, each its own test on a page of only that section, made and
 * kept like the other baselines (shots.ts).
 */
import { expect, test, type Page } from '@playwright/test';
import { AXE_GROUPS, AXE_TEST_MS, expectNoViolations, nameOf, WHOLE_PAGE_RULES } from './axe';
import { box, openOnly, openSections, SECTION_IDS } from './open';
import { matchesItsScreenshot } from './shots';

/** The floor's address, in dark. */
const FLOOR = '/?theme=dark&floor=1';

/**
 * Checks that the page opened is the floor.
 * @param page - The test's page
 * @returns When it is
 */
const expectFloor = (page: Page): Promise<void> =>
  expect(page.locator('html[data-floor]')).toHaveCount(1);

for (const id of SECTION_IDS) {
  test(`the ${id} section on the floor matches its screenshot`, async ({ page }) => {
    await matchesItsScreenshot(page, FLOOR, id, `floor-${id}.png`, expectFloor);
  });
}

for (const ids of AXE_GROUPS) {
  test(`axe finds no violations on the floor: ${nameOf(ids)}`, async ({ page }) => {
    test.setTimeout(AXE_TEST_MS);
    await openOnly(page, FLOOR, ids);
    await expectFloor(page);
    await expectNoViolations(page);
  });
}

test('axe finds no violations between sections on the floor', async ({ page }) => {
  test.setTimeout(AXE_TEST_MS);
  await openOnly(page, FLOOR, SECTION_IDS);
  await expectFloor(page);
  await expectNoViolations(page, WHOLE_PAGE_RULES);
});

test.describe('on the sections it names', () => {
  test.beforeEach(async ({ page }) => {
    await openSections(page, FLOOR);
    await expectFloor(page);
  });

  test('the themed tokens come from webkit-fallbacks.css, not light-dark()', async ({ page }) => {
    const surface = await page.evaluate(() =>
      getComputedStyle(document.documentElement).getPropertyValue('--surface').trim(),
    );
    expect(surface).not.toContain('light-dark');
    // The dark surface, as the fallback file repeats it.
    expect(surface).toMatch(/^oklch\(21% 0?\.028 303\.7\)$/);
  });

  test('a pressed Button keeps its rest corner where corner-shape is missing', async ({ page }) => {
    const radius = await page
      .locator('#button [data-scheme="light"] button[data-force="press"]')
      .first()
      .evaluate((el) => getComputedStyle(el).borderTopLeftRadius);
    // --radius-control (8px), not the bevel a press takes where corner-shape exists: call 29.
    expect(radius).toBe('8px');
  });

  test('the Select falls back to the native list', async ({ page }) => {
    const select = page.locator('#select [data-scheme="light"] select').first();
    expect(await select.evaluate((el) => getComputedStyle(el).appearance)).not.toBe('base-select');
    await expect(select.locator('button')).toHaveCount(0);
  });

  test('a hint placed without an anchor stays over its trigger as the page scrolls', async ({
    page,
  }) => {
    const hint = page.locator('#tooltip [data-scheme="light"] [role="tooltip"][data-open]').first();
    const trigger = hint.locator('xpath=..').getByRole('button');
    await trigger.scrollIntoViewIfNeeded();
    for (const by of [60, -40]) {
      await page.evaluate((y) => scrollBy(0, y), by);
      await expect
        .poll(async () => {
          const [tip, button] = [await box(hint), await box(trigger)];
          const gap = button.y - (tip.y + tip.height);
          return gap > 0 && gap < 16;
        })
        .toBe(true);
    }
  });
});
