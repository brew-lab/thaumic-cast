/*
 * Opening the catalogue for a behaviour test. A page of every section takes headless WebKit
 * seconds to draw and keeps some 80 animations running, so a test opens a page of only the
 * sections its file names (`?section=`, Catalogue.tsx): the same components and stylesheets,
 * fewer of them.
 */
import { readFileSync } from 'node:fs';
import {
  expect,
  test,
  type FrameLocator,
  type JSHandle,
  type Locator,
  type Page,
} from '@playwright/test';

/** Every section id, in page order, as sections/index.ts lists them. */
export const SECTION_IDS: string[] = [
  ...readFileSync(new URL('../sections/index.ts', import.meta.url), 'utf8').matchAll(
    /^ {4}id: '([a-z0-9-]+)',$/gm,
  ),
].map((match) => match[1]);

/**
 * How long a page, or a window in it, may take to be ready once it has loaded, in ms. Every section
 * at once takes WebKit 6 s on a quick computer, and on a CI runner now and then more than the 15 s
 * an `expect` waits.
 */
export const READY_MS = 60_000;

const named = new Map<string, string[]>();

/**
 * The sections a test file names: each id written in quotes or after a `#`. A role or a word
 * that is also an id ('button') draws a section the file may not need, which costs a little
 * time and nothing else; a section a test needs but never names fails the test loudly.
 * @param file - The test file's path
 * @returns The ids, in page order
 */
function sectionsNamedIn(file: string): string[] {
  let ids = named.get(file);
  if (!ids) {
    const source = readFileSync(file, 'utf8');
    ids = SECTION_IDS.filter((id) => new RegExp(`['"\`#]${id}(?![a-z0-9-])`).test(source));
    named.set(file, ids);
  }
  return ids;
}

/**
 * Waits until a page is ready (main.tsx sets data-ready a second after load).
 * @param at - The page, or a window in it
 */
export async function untilReady(at: Page | FrameLocator): Promise<void> {
  await expect(at.locator('html[data-ready]')).toHaveCount(1, { timeout: READY_MS });
}

/**
 * Opens the catalogue with only the sections the running test's file names, and waits until
 * the page is ready.
 * @param page - The test's page
 * @param address - The address as it would open the whole page, e.g. `/?theme=light#size`
 */
export async function openSections(page: Page, address: string): Promise<void> {
  const ids = sectionsNamedIn(test.info().file);
  expect(ids.length, 'the test file names no section').toBeGreaterThan(0);
  await openOnly(page, address, ids);
}

/**
 * Opens the catalogue with only the given sections, and waits until the page is ready.
 * @param page - The test's page
 * @param address - The address as it would open the whole page, e.g. `/?theme=light#size`
 * @param ids - The sections to draw
 */
export async function openOnly(page: Page, address: string, ids: string[]): Promise<void> {
  const [path, hash = ''] = address.split('#');
  const join = path.includes('?') ? '&' : '?';
  await page.goto(`${path}${join}section=${ids.join(',')}${hash ? `#${hash}` : ''}`);
  await untilReady(page);
  await expect(page.locator('main > section.section[id]')).toHaveCount(ids.length);
}

/**
 * The bounding box of an element, or a failure.
 * @param el - The element
 * @returns Its box
 */
export async function box(
  el: Locator,
): Promise<{ x: number; y: number; width: number; height: number }> {
  const b = await el.boundingBox();
  if (!b) throw new Error('not laid out');
  return b;
}

/**
 * Records what the Announcer's polite region says from here on.
 * @param page - The test's page
 * @returns What it has said, in order, read with `jsonValue()`
 */
export const recordSaid = (page: Page): Promise<JSHandle<string[]>> =>
  page.evaluateHandle(() => {
    const region = document.querySelector('[role="status"]')!;
    const said: string[] = [];
    new MutationObserver(() => region.textContent && said.push(region.textContent)).observe(
      region,
      { childList: true, characterData: true, subtree: true },
    );
    return said;
  });

/**
 * Reads a duration token where an element sees it.
 * @param at - The element
 * @param token - The token, e.g. `--dur-shape`
 * @returns Its value, in ms
 */
export const durationOf = (at: Locator, token: string): Promise<number> =>
  at.evaluate((el, name) => {
    const value = getComputedStyle(el).getPropertyValue(name).trim();
    return parseFloat(value) * (value.endsWith('ms') ? 1 : 1000);
  }, token);

/**
 * Stops the page's timers and frame callbacks where they are, once the page is ready: from
 * here on they run only as far as `page.clock.runFor()` takes them. A state that lasts a set
 * time (busy, "Copied") then lasts for as long as the test looks at it, however slow the
 * runner. CSS transitions and animations keep their own clock.
 * @param page - The test's page
 */
export async function stopClock(page: Page): Promise<void> {
  await page.clock.install();
  // A clock can only be stopped ahead of where it is, so it stops well ahead: a slow runner
  // may take seconds between the two calls.
  await page.clock.pauseAt(Date.now() + 60_000);
}

/**
 * Waits for every finite animation on the page to finish, so a check reads each element at
 * rest rather than mid-fade (axe would take a half-faded colour for low contrast). Infinite
 * ones (a busy Button's Clacks) never finish and are left running, as are animations on other
 * timelines (scroll-driven ones).
 * @param page - The test's page
 */
export async function finishAnimations(page: Page): Promise<void> {
  await page.evaluate(() =>
    Promise.all(
      document
        .getAnimations()
        .filter(
          (a) =>
            a.timeline === document.timeline &&
            a.effect?.getComputedTiming().iterations !== Infinity,
        )
        .map((a) => a.finished.catch(() => undefined)),
    ),
  );
}
