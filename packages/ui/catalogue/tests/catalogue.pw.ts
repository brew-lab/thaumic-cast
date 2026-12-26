/*
 * The catalogue checks (DESIGN.md §10 row 6).
 *
 * axe (axe.ts): every section, with the page in light and in dark (each section also draws
 * both schemes side by side).
 *
 * Both run in the Chromium and the WebKit project (playwright.config.ts).
 *
 * Screenshots: one per section (both schemes are in it), each its own test on a page of
 * only that section (shots.ts), so a change to one section never moves another's picture and
 * the CI shards share the sections out. They run only with DS_SCREENSHOTS=1, which CI sets;
 * shots.ts says how a baseline is made and committed.
 */
import { expect, test } from '@playwright/test';
import { AXE_GROUPS, AXE_TEST_MS, expectNoViolations, nameOf, WHOLE_PAGE_RULES } from './axe';
import { openOnly, SECTION_IDS } from './open';
import { matchesItsScreenshot } from './shots';

for (const id of SECTION_IDS) {
  test(`the ${id} section matches its screenshot`, async ({ page }) => {
    await matchesItsScreenshot(page, '/?theme=light', id, `${id}.png`);
  });
}

// The tests above come from sections/index.ts as open.ts reads it; a section that reading
// missed would have no picture, so the page drawn is the list's check.
test('every section drawn has a screenshot test', async ({ page }) => {
  test.setTimeout(120_000);
  await page.goto('/?theme=light');
  await expect(page.locator('html[data-ready]')).toHaveCount(1);
  // The catalogue's own sections: a specimen's PopupShell draws a <main> of its own.
  const drawn = await page
    .locator('main > section.section[id]')
    .evaluateAll((els) => els.map((e) => e.id));
  expect(drawn).toEqual(SECTION_IDS);
});

const THEMES = ['light', 'dark'] as const;

for (const theme of THEMES) {
  for (const ids of AXE_GROUPS) {
    test(`axe finds no violations with the page in ${theme}: ${nameOf(ids)}`, async ({ page }) => {
      test.setTimeout(AXE_TEST_MS);
      await openOnly(page, `/?theme=${theme}`, ids);
      await expectNoViolations(page);
    });
  }
}

test('axe finds no violations between sections', async ({ page }) => {
  test.setTimeout(AXE_TEST_MS);
  // The theme changes no id and no title, so one is enough.
  await openOnly(page, '/?theme=light', SECTION_IDS);
  await expectNoViolations(page, WHOLE_PAGE_RULES);
});
