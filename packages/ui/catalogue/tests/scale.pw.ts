/*
 * What a scaled display draws. Windows scales its screens by 125 %, 150 % and 175 %, where a
 * border is cut down to whole pixels of the screen and a length is not. So the browser is
 * started at that scale: a page's emulated deviceScaleFactor leaves the border at 1px, and so
 * hides what it does. Only Chromium can be started so.
 */
import { expect, test as base } from '@playwright/test';
import { box, openSections } from './open';

const test = base.extend<{ scale: number }>({
  scale: [1, { option: true }],
  page: async ({ playwright, scale }, use) => {
    const browser = await playwright.chromium.launch({
      args: [`--force-device-scale-factor=${scale}`],
    });
    const page = await browser.newPage({ viewport: null, deviceScaleFactor: undefined });
    expect(await page.evaluate(() => devicePixelRatio)).toBe(scale);
    await use(page);
    await browser.close();
  },
});

test.skip(({ browserName }) => browserName !== 'chromium', 'only Chromium starts at a scale');

for (const scale of [1.25, 1.5, 1.75]) {
  test.describe(`at ${scale * 100} %`, () => {
    test.use({ scale });

    test('the choice beside Cast is drawn exactly as tall as Cast', async ({ page }) => {
      await openSections(page, '/?theme=light#cast-bar-choice');
      for (const density of ['popup', 'desktop']) {
        const bars = page.locator(
          `#cast-bar-choice [data-scheme="light"] [data-density="${density}"]`,
        );
        const cast = bars.getByRole('button', { name: 'Cast to 1 room' }).first();
        const choice = cast.locator('xpath=..').getByRole('button', { name: 'Low delay' });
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
    });

    test("a switch's thumb is as far from every edge it rests by", async ({ page }) => {
      await openSections(page, '/?theme=light#switch');
      const gaps = await page.locator('#switch [role="switch"]').evaluateAll((tracks) =>
        tracks.map((track) => {
          const [out, thumb] = [track, track.firstElementChild!].map((el) =>
            el.getBoundingClientRect(),
          );
          const on = track.getAttribute('aria-checked') === 'true';
          return {
            above: thumb.top - out.top,
            below: out.bottom - thumb.bottom,
            beside: on ? out.right - thumb.right : thumb.left - out.left,
          };
        }),
      );
      expect(gaps.length).toBeGreaterThan(0);
      for (const { above, below, beside } of gaps) {
        expect(below).toBeCloseTo(above, 1);
        expect(beside).toBeCloseTo(above, 1);
      }
    });
  });
}
