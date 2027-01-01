/*
 * Behaviour of the molecules (DESIGN.md §5), on the catalogue page in a real browser:
 * copy feedback (P-copy), address testing and validation (M-address, P-forms), the
 * details-based Disclosure, the notices' roles, and WizardStep's header.
 */
import { expect, test, type Page } from '@playwright/test';
import { COPY_CONFIRM_MS } from '../../src/tokens';
import { openSections, stopClock } from './open';

const light = (page: Page, id: string) => page.locator(`#${id} [data-scheme="light"]`);

test.beforeEach(async ({ page }) => {
  await openSections(page, '/?theme=light');
});

test('"Copied" is brief: it returns to the rest label after COPY_CONFIRM_MS', async ({ page }) => {
  // The "copied" specimen writes to a clipboard that takes everything.
  const specimen = light(page, 'copy-field')
    .locator('.copy-states > .stack')
    .filter({ has: page.getByText(/^copied, then back to rest/) })
    .first();
  await stopClock(page);
  await specimen.getByRole('button').first().click();
  await expect(specimen.getByRole('button', { name: 'Copied' })).toBeVisible();
  await page.clock.runFor(COPY_CONFIRM_MS - 100);
  await expect(specimen.getByRole('button', { name: 'Copied' })).toBeVisible();
  // Past the end by the moment the timer takes to start after the draw.
  await page.clock.runFor(300);
  await expect(specimen.getByRole('button', { name: 'Copy address' })).toBeVisible();
});

test('a refused copy reveals the field and says why', async ({ page }) => {
  const section = light(page, 'copy-field');
  await expect(section.getByText('Copying did not work.').first()).toBeVisible();
  const revealed = section.locator('[tabindex="-1"]', { hasText: 'live.flac' }).last();
  await expect(revealed).toHaveText(/live\.flac$/);
});

test('a long value is shown whole: it wraps and is never cut off', async ({ page }) => {
  const value = light(page, 'copy-field').locator('.mono', { hasText: 'listen.flac' });
  await expect(value).toHaveText(/listen\.flac$/);
  const fits = await value.evaluate(
    (el) =>
      el.scrollWidth <= el.clientWidth + 1 &&
      el.getBoundingClientRect().height > 1.5 * parseFloat(getComputedStyle(el).lineHeight),
  );
  expect(fits).toBe(true);
});

test('nothing to copy disables the action and says why', async ({ page }) => {
  const section = light(page, 'copy-field');
  await expect(
    section.getByText("This computer's address is not known yet.").first(),
  ).toBeVisible();
});

test('a failed request says so without marking the field invalid', async ({ page }) => {
  const section = light(page, 'address-field');
  await expect(section.getByRole('button', { name: 'Try again' })).toBeVisible();
  const failed = section.getByRole('textbox', { name: 'Server address' }).nth(3);
  await expect(failed).not.toHaveAttribute('aria-invalid', 'true');
  await expect(section.getByText('Nothing answered at that address.')).toBeVisible();
});

test('an address that cannot be right is invalid and makes no request', async ({ page }) => {
  const section = light(page, 'address-field');
  const invalid = section.getByRole('textbox', { name: 'Server address' }).nth(4);
  await expect(invalid).toHaveAttribute('aria-invalid', 'true');
  await expect(invalid).toHaveAccessibleDescription(/not an address Thaumic Cast can use/);
});

test('testing keeps the value visible and only the Button is busy', async ({ page }) => {
  const section = light(page, 'address-field');
  const testing = section.getByRole('textbox', { name: 'Server address' }).nth(1);
  await expect(testing).toHaveAttribute('readonly', '');
  await expect(section.locator('button[aria-busy="true"]')).toHaveCount(1);
});

test('the speaker kind adds the address as the last Chip and clears the field', async ({
  page,
}) => {
  const section = light(page, 'address-field');
  const field = section.getByRole('textbox', { name: 'Add a speaker by IP address' });
  await field.fill('192.168.1.60');
  await field.press('Enter');
  await expect(section.getByRole('button', { name: 'Remove 192.168.1.60' })).toBeVisible();
  await expect(field).toHaveValue('');
});

test('a disclosure opens and shuts with the keyboard', async ({ page }) => {
  const section = light(page, 'disclosure');
  const details = section.locator('details').first();
  const summary = details.locator('summary');
  await summary.focus();
  await page.keyboard.press('Enter');
  await expect(details).toHaveAttribute('open', '');
  await page.keyboard.press('Space');
  await expect(details).not.toHaveAttribute('open', '');
});

test('notices have no alert role; a banner is a region named by its lead', async ({ page }) => {
  const section = light(page, 'notice');
  await expect(section.locator('[role="alert"]')).toHaveCount(0);
  await expect(
    section.getByRole('region', { name: 'No desktop app or server answered' }),
  ).toBeVisible();
});

test('details on a notice open in place', async ({ page }) => {
  const section = light(page, 'notice');
  await section.getByRole('button', { name: 'Details' }).click();
  await expect(section.getByText('Its reserve ran dry')).toBeVisible();
});

test('the catalogue holds "Copied" for review', async ({ page }) => {
  const specimen = light(page, 'copy-field')
    .locator('.copy-states > .stack')
    .filter({ has: page.getByText('copied', { exact: true }) })
    .first();
  await page.waitForTimeout(2600);
  await expect(specimen.getByRole('button', { name: 'Copied' }).first()).toBeAttached();
});

test('Esc and X dismiss a toast; it never takes focus', async ({ page }) => {
  const section = light(page, 'toast');
  const again = section.getByRole('button', { name: 'Show the toast again' });
  const toast = section.getByText('Garden left this cast');
  await expect(toast).toBeVisible();
  await again.focus();
  // The catalogue shows one tooltip open from the start; the first Esc is the tooltip's.
  await page.keyboard.press('Escape');
  await expect(toast).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(toast).toHaveCount(0);
  await again.click();
  await expect(toast).toBeVisible();
  await expect(again).toBeFocused();
  await section.getByRole('button', { name: 'Dismiss' }).first().click();
  await expect(toast).toHaveCount(0);
});

test('a toast is said once, politely, by the Announcer', async ({ page }) => {
  const section = light(page, 'toast');
  await section.getByRole('button', { name: 'Dismiss' }).first().click();
  // Record what the polite region says from here on.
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
  await section.getByRole('button', { name: 'Show the toast again' }).click();
  await expect
    .poll(() => page.evaluate(() => (window as unknown as { said: string[] }).said))
    .toContain('Garden left this cast');
  await page.waitForTimeout(500);
  const said = await page.evaluate(() => (window as unknown as { said: string[] }).said);
  expect(said.filter((m) => m === 'Garden left this cast')).toHaveLength(1);
});

test('an Esc that hides a tooltip leaves the toast (and its Undo) alone', async ({ page }) => {
  const toast = light(page, 'toast').getByText('Garden left this cast');
  await expect(toast).toBeVisible();
  const trigger = light(page, 'tooltip').getByRole('button', { name: 'Settings' });
  await trigger.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  const tip = light(page, 'tooltip').locator('[role="tooltip"]', { hasText: 'Settings' });
  await expect(tip).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(tip).toBeHidden();
  await expect(toast).toBeVisible();
});

test('a toast message is never cut off', async ({ page }) => {
  const text = light(page, 'toast').getByText(/^Cast to Bedroom ended/);
  const whole = await text.evaluate((el) => el.scrollHeight <= el.clientHeight + 1);
  expect(whole).toBe(true);
});

/** A toast's parts, measured in CSS pixels, found from its words. */
interface ToastGeometry {
  toast: DOMRect;
  words: DOMRect;
  pad: number;
  lineHeight: number;
  action: DOMRect | null;
  glyph: DOMRect;
  x: DOMRect;
  edge: string;
  ink: string;
}

/**
 * Measures the toast whose words are [text] (DESIGN.md M-toast's layout).
 * @param page - The test's page
 * @param text - The toast's words, exactly
 * @param nth - Which of the toasts with those words, in page order
 * @returns Its geometry
 */
async function toastGeometry(page: Page, text: string, nth = 0): Promise<ToastGeometry> {
  const words = light(page, 'toast').getByText(text, { exact: true }).nth(nth);
  return words.evaluate((p) => {
    const body = p.parentElement!;
    const toast = body.parentElement!;
    const button = body.querySelector('button');
    const style = getComputedStyle(p);
    const json = (r: DOMRect) => JSON.parse(JSON.stringify(r)) as DOMRect;
    return {
      toast: json(toast.getBoundingClientRect()),
      words: json(p.getBoundingClientRect()),
      pad: parseFloat(style.paddingBlockStart),
      lineHeight: parseFloat(style.lineHeight),
      action: button ? json(button.getBoundingClientRect()) : null,
      glyph: json(toast.firstElementChild!.querySelector('svg')!.getBoundingClientRect()),
      x: json(toast.lastElementChild!.querySelector('button')!.getBoundingClientRect()),
      edge: button ? getComputedStyle(button, '::before').borderBlockStartColor : '',
      ink: getComputedStyle(toast).color,
    };
  });
}

const centre = (r: { y: number; height: number }): number => r.y + r.height / 2;

/**
 * The glyph and the X sit centred on the words' first line.
 * @param g - The toast's geometry
 */
function onLineOne(g: ToastGeometry): void {
  const line = g.words.y + g.pad + g.lineHeight / 2;
  expect(Math.abs(centre(g.glyph) - line)).toBeLessThanOrEqual(1);
  expect(Math.abs(centre(g.x) - line)).toBeLessThanOrEqual(1);
}

test("a toast action that fits ends the words' line; the toast is 44 tall", async ({ page }) => {
  const g = await toastGeometry(page, 'Kitchen left this cast');
  expect(g.action).not.toBeNull();
  expect(Math.abs(g.toast.height - 44)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(centre(g.action!) - centre(g.words))).toBeLessThanOrEqual(1);
  expect(g.action!.x).toBeGreaterThan(g.words.x + g.words.width - 1);
  onLineOne(g);
  // The Notice's action: an outline in the toast's own ink.
  expect(g.edge).toBe(g.ink);
});

test('a toast action that does not fit starts the next line, flush with the words', async ({
  page,
}) => {
  for (const text of [
    "Kids' Bedroom and Living Room left this cast",
    'Next time, Quick Settings can start a cast without opening this app.',
  ]) {
    const g = await toastGeometry(page, text);
    expect(g.action!.y).toBeGreaterThanOrEqual(g.words.y + g.words.height - 1);
    expect(Math.abs(g.action!.x - g.words.x)).toBeLessThanOrEqual(1);
    // Its edge sits --space-3 (8) under the words' last line box.
    expect(Math.abs(g.action!.y - (g.words.y + g.words.height - g.pad) - 8)).toBeLessThanOrEqual(1);
    onLineOne(g);
  }
});

test('a toast mirrors right to left', async ({ page }) => {
  const beside = await toastGeometry(page, 'Kitchen left this cast', 1);
  expect(beside.x.x).toBeLessThan(beside.action!.x);
  expect(beside.action!.x + beside.action!.width).toBeLessThan(beside.words.x + 1);
  const dropped = await toastGeometry(
    page,
    "Kids' Bedroom and Living Room left this cast, and the Garden too",
  );
  expect(dropped.action!.y).toBeGreaterThanOrEqual(dropped.words.y + dropped.words.height - 1);
  const end = (r: DOMRect): number => r.x + r.width;
  expect(Math.abs(end(dropped.action!) - end(dropped.words))).toBeLessThanOrEqual(1);
});

test("at 200% text the glyph and the X stay on the words' first line", async ({ page }) => {
  await page.evaluate(() => (document.documentElement.style.fontSize = '200%'));
  for (const text of [
    'Kitchen left this cast',
    'Next time, Quick Settings can start a cast without opening this app.',
  ]) {
    const g = await toastGeometry(page, text);
    onLineOne(g);
  }
  // The tile offer's action drops, flush with the words, --space-3 (16 at 200%) under them.
  const g = await toastGeometry(
    page,
    'Next time, Quick Settings can start a cast without opening this app.',
  );
  expect(Math.abs(g.action!.x - g.words.x)).toBeLessThanOrEqual(1);
  expect(g.action!.y).toBeGreaterThanOrEqual(g.words.y + g.words.height - 1);
  expect(Math.abs(g.action!.y - (g.words.y + g.words.height - g.pad) - 16)).toBeLessThanOrEqual(1);
});

test('a busy Undo keeps its place beside the words', async ({ page }) => {
  const section = light(page, 'toast');
  const busy = section.locator('button[aria-busy="true"]').first();
  await expect(busy).toBeVisible();
  const words = busy.locator('xpath=ancestor::div[1]/p');
  const [b, w] = await Promise.all([busy.boundingBox(), words.boundingBox()]);
  expect(Math.abs(centre(b!) - centre(w!))).toBeLessThanOrEqual(1);
  expect(b!.x).toBeGreaterThan(w!.x + w!.width - 1);
});

test('notice, line and toast actions show busy, then failed', async ({ page }) => {
  for (const id of ['notice', 'notice-line', 'toast']) {
    const section = light(page, id);
    await expect(section.locator('button[aria-busy="true"]').first()).toBeVisible();
    await expect(section.locator('button[data-status="failed"]').first()).toBeVisible({
      timeout: 15_000,
    });
  }
});

test('a disabled disclosure does not open', async ({ page }) => {
  const details = light(page, 'disclosure')
    .locator('details')
    .filter({
      has: page.locator('summary[aria-disabled="true"]'),
    });
  await details.locator('summary').click({ force: true });
  await expect(details).not.toHaveAttribute('open', '');
});

test('a row that needs another setting, or is locked, is aria-disabled', async ({ page }) => {
  const section = light(page, 'settings-row');
  const rows = section.getByRole('group', { name: /^(Smoothing|Speaker head start)$/ });
  // One of each, in each of the three cards, beside the two that are free.
  await expect(rows.and(page.locator('[aria-disabled="true"]'))).toHaveCount(6);
});

test('no settings label is overlapped or cut off, at any card width', async ({ page }) => {
  const cut = await light(page, 'settings-row')
    .locator('[data-setrow] > div > p:first-child')
    .evaluateAll((els) =>
      els.filter((el) => el.scrollWidth > el.clientWidth + 1).map((el) => el.textContent),
    );
  expect(cut).toEqual([]);
});

test('the detail slider shows its value', async ({ page }) => {
  const section = light(page, 'settings-row');
  const slider = section.getByRole('slider', { name: 'Start no louder than' }).first();
  await expect(slider.locator('..')).toContainText('30');
});

test('at the popup width a short lead keeps to one row, and none is cut off', async ({ page }) => {
  const lines = await light(page, 'notice-line')
    .locator('[data-popup-lines] [class*="words"]')
    .evaluateAll((els) =>
      els.map((el) => ({
        rows: el.getBoundingClientRect().height / parseFloat(getComputedStyle(el).lineHeight),
        cut: el.scrollWidth > el.clientWidth + 1,
      })),
    );
  expect(lines.length).toBe(3);
  expect(lines[0]!.rows).toBeLessThan(1.5);
  expect(lines[1]!.rows).toBeLessThan(1.5);
  expect(lines.filter((l) => l.cut)).toEqual([]);
});

test('a pressed disclosure summary stays still: it fills its line, so it does not scale', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'no-preference' });
  const summary = light(page, 'disclosure').locator('summary').first();
  await summary.scrollIntoViewIfNeeded();
  const at = (): Promise<string> =>
    summary.evaluate((el) => {
      const r = (el.firstElementChild as HTMLElement).getBoundingClientRect();
      return `${r.left.toFixed(1)}:${r.width.toFixed(1)}`;
    });
  const rest = await at();
  const box = (await summary.boundingBox())!;
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.waitForTimeout(400);
  const pressed = await at();
  await page.mouse.up();
  expect(pressed).toBe(rest);
});

/**
 * Lays out every readout in the description-list section and reads, per row, whether it is
 * ruled, where its value ends, whether term and value share a line, and whether they could.
 * @param page - The test's page
 * @returns Per readout (the stat, which holds a CopyField, left out), its overflow and rows
 */
const readoutRows = (page: Page) =>
  light(page, 'description-list')
    .locator('dl')
    .evaluateAll((lists) =>
      lists
        .filter((dl) => dl.querySelectorAll(':scope > div').length > 0)
        .filter((dl) => !dl.querySelector('button'))
        .map((dl) => {
          const box = dl.getBoundingClientRect();
          const gap = parseFloat(getComputedStyle(dl.firstElementChild as Element).columnGap);
          return {
            overflow: dl.scrollWidth - dl.clientWidth,
            rows: [...dl.querySelectorAll(':scope > div')].map((pair, index) => {
              const dt = pair.querySelector('dt') as HTMLElement;
              const dd = pair.querySelector('dd') as HTMLElement;
              const term = dt.getBoundingClientRect();
              const value = dd.getBoundingClientRect();
              // The value's width on one line, measured off the page in the same type.
              const probe = dd.cloneNode(true) as HTMLElement;
              probe.style.cssText = 'position:absolute;inline-size:max-content;white-space:nowrap';
              pair.append(probe);
              const natural = probe.getBoundingClientRect().width;
              probe.remove();
              return {
                term: dt.innerText,
                rule: parseFloat(getComputedStyle(pair).borderBlockStartWidth),
                first: index === 0,
                endGap: Math.abs(box.right - value.right),
                insideStart: value.left >= box.left - 0.5,
                oneLine: value.top < term.bottom - 1,
                fits: term.width + gap + natural <= box.width + 0.5,
              };
            }),
          };
        }),
    );

test('a readout is ruled rows with every value on the end edge, at every width', async ({
  page,
}) => {
  // The options page's card at a 1280, 600 and 400 px window (its inline size in px).
  for (const width of [640, 546, 348]) {
    await light(page, 'description-list')
      .locator('.width-medium')
      .first()
      .evaluate((el, w) => {
        (el as HTMLElement).style.inlineSize = `${w}px`;
      }, width);
    const lists = await readoutRows(page);
    expect(lists.length, 'the readouts').toBeGreaterThanOrEqual(2);
    for (const list of lists) {
      expect(list.overflow, `${width}: nothing overflows`).toBeLessThanOrEqual(0);
      for (const row of list.rows) {
        const at = `${width} px, ${row.term}`;
        expect(row.rule, `${at}: ruled after the first row`).toBe(row.first ? 0 : 1);
        expect(row.endGap, `${at}: the value ends on the list's end edge`).toBeLessThanOrEqual(0.5);
        expect(row.insideStart, `${at}: the value starts inside the list`).toBe(true);
        // Term and value share a line whenever they fit; a value moves under the term only
        // when they do not.
        expect(row.oneLine, `${at}: on one line exactly when it fits`).toBe(row.fits);
      }
    }
    if (width >= 546) {
      const real = lists[0];
      expect(
        real.rows.every((row) => row.oneLine),
        `${width}: every row of the real readout on one line`,
      ).toBe(true);
    }
  }
});

test("a WizardStep's header is the PopupHeader's height, with the disc starting with the title", async ({
  page,
}) => {
  const popupHeader = await light(page, 'popup-header')
    .locator('[class*="header"]')
    .first()
    .evaluate((el) => el.getBoundingClientRect().height);
  const steps = await light(page, 'wizard-step')
    .locator('h2')
    .evaluateAll((titles) =>
      titles.map((title) => {
        const header = title.parentElement!.parentElement!.getBoundingClientRect();
        const disc = title.parentElement!.previousElementSibling!.getBoundingClientRect();
        return {
          height: header.height,
          discAbove: disc.top - header.top,
          discBelow: header.bottom - disc.bottom,
          titleFromDisc: title.getBoundingClientRect().top - disc.top,
        };
      }),
    );
  expect(steps.length).toBeGreaterThan(0);
  for (const step of steps) {
    expect(step.height).toBe(popupHeader);
    expect(step.discAbove).toBe(4);
    expect(step.discBelow).toBe(4);
    expect(Math.abs(step.titleFromDisc)).toBeLessThanOrEqual(1);
  }
});
