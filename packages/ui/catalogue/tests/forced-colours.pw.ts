/*
 * The controls in a light and a dark contrast theme (DESIGN.md T-focus): the theme replaces
 * their colours, and each can still be seen, and its state told.
 */
import { expect, test } from '@playwright/test';
import { openOnly } from './open';

test.skip(
  ({ browserName }) => browserName !== 'chromium',
  'Only Chromium emulates forced colours.',
);

for (const colorScheme of ['light', 'dark'] as const) {
  test.describe(`in a ${colorScheme} contrast theme`, () => {
    test.use({ forcedColors: 'active', colorScheme });

    test('a check, a dot and a thumb stand out from what they are drawn on', async ({ page }) => {
      await openOnly(page, '/', ['checkbox', 'radio', 'switch']);
      const contrasts = await page
        .locator('main :is([role="switch"], input:checked)')
        .evaluateAll((controls) => {
          const pen = document.createElement('canvas').getContext('2d')!;
          const ground = getComputedStyle(document.body).backgroundColor;
          // WCAG luminance, over the ground: an empty radio is see-through.
          const luminance = (colour: string): number => {
            for (const fill of [ground, colour]) {
              pen.fillStyle = fill;
              pen.fillRect(0, 0, 1, 1);
            }
            const [r, g, b] = [...pen.getImageData(0, 0, 1, 1).data].map((byte) => {
              const c = byte / 255;
              return c <= 0.04045 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
            });
            return 0.2126 * r! + 0.7152 * g! + 0.0722 * b!;
          };
          return controls.map((control) => {
            const mark = getComputedStyle(control.firstElementChild ?? control.nextElementSibling!);
            const ink = control.matches('[type="checkbox"]') ? mark.color : mark.backgroundColor;
            const pair = [ink, getComputedStyle(control).backgroundColor].map(luminance);
            return (Math.max(...pair) + 0.05) / (Math.min(...pair) + 0.05);
          });
        });
      expect(contrasts.length).toBeGreaterThan(10);
      // WCAG 1.4.11's floor for the parts that show a control's state.
      expect(contrasts.filter((contrast) => contrast < 3)).toEqual([]);
    });

    test('a slider draws its track, even with no level to show', async ({ page }) => {
      await openOnly(page, '/', ['slider']);
      const slider = page.getByRole('slider', { name: 'Study volume' }).first();
      const drawn = await slider.screenshot();
      await slider.evaluate((el) => (el.style.opacity = '0'));
      expect(drawn.equals(await slider.screenshot())).toBe(false);
    });

    test("a busy Button's Clacks take the colour of its words", async ({ page }) => {
      await openOnly(page, '/', ['button']);
      const busy = page.locator('main').getByRole('button', { name: 'Working…' });
      const inks = await busy.evaluateAll((buttons) =>
        buttons.map((button) => [
          getComputedStyle(button.querySelector('[aria-hidden] > span')!).backgroundColor,
          getComputedStyle(button).color,
        ]),
      );
      expect(inks.length).toBeGreaterThan(0);
      for (const [clacks, words] of inks) expect(clacks).toBe(words);
    });

    test('a control with no edge at rest draws one', async ({ page }) => {
      await openOnly(page, '/', ['icon-button']);
      const settings = page.locator('main').getByRole('button', { name: 'Settings' }).first();
      await expect(settings).toHaveCSS('border-top-style', 'solid');
    });

    test('a surface over the page draws the edge its shadow gave it', async ({ page }) => {
      await openOnly(page, '/', ['select', 'tooltip']);
      await expect(page.locator('[role="tooltip"]').first()).toHaveCSS('border-top-style', 'solid');
      const list = await page
        .locator('main select')
        .first()
        .evaluate((el) => getComputedStyle(el, '::picker(select)').borderTopStyle);
      expect(list).toBe('solid');
      await page.goto('/?frame=dialog&open=1');
      await expect(page.getByRole('dialog')).toHaveCSS('outline-style', 'solid');
      // The edge takes no room: a Dialog at its full width still has its actions in a row.
      const actions = page.getByRole('button', { name: 'Cancel' }).locator('..');
      await expect(actions).toHaveCSS('flex-direction', 'row');
    });
  });
}
