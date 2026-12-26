/*
 * The axe checks (DESIGN.md §10 row 6), against WCAG 2.2 A and AA. axe reads the catalogue a
 * few sections at a time, each group on a page of its own, so the CI shards can share them.
 * What no group can see, an id used in two of them or a title two frames share, is read on the
 * whole page.
 */
import AxeBuilder from '@axe-core/playwright';
import { expect, type Page } from '@playwright/test';
import { finishAnimations, SECTION_IDS } from './open';

/** How many sections axe reads on one page. */
const GROUP = 8;

/** Every section id, in page order, in the groups axe reads them in. */
export const AXE_GROUPS: string[][] = Array.from(
  { length: Math.ceil(SECTION_IDS.length / GROUP) },
  (_, i) => SECTION_IDS.slice(i * GROUP, (i + 1) * GROUP),
);

/** The rules that compare one part of a page with another, however far apart. */
export const WHOLE_PAGE_RULES = ['duplicate-id-aria', 'frame-title-unique'];

/** How long a page's windows may take to load, all at once, in ms: axe allows as long to read. */
const WINDOWS_MS = 60_000;

/** The time limit of an axe test, set before it opens its page: opening, windows and reading. */
export const AXE_TEST_MS = 3 * WINDOWS_MS;

/** A rule that reports elements in every window: with it, a window with no result was not read. */
const IN_EVERY_WINDOW = 'aria-valid-attr';

/**
 * Names a group in a test's title.
 * @param ids - The group
 * @returns Its first and last section
 */
export const nameOf = (ids: string[]): string => `${ids[0]} to ${ids.at(-1)}`;

/** What a run of axe finds. */
type AxeResults = Awaited<ReturnType<AxeBuilder['analyze']>>;

/**
 * Says what axe found, for a failure to show.
 * @param found - The rules broken
 * @returns Each rule, with the elements that break it
 */
const named = (found: AxeResults['violations']): string[] =>
  found.map((v) => `${v.id}: ${v.help} (${v.nodes.map((n) => n.target.join(' ')).join(', ')})`);

/**
 * Checks that axe finds no violations on the page as it is open.
 * @param page - The test's page
 * @param rules - The rules to run; every WCAG 2.2 A and AA rule when left out
 */
export async function expectNoViolations(page: Page, rules?: string[]): Promise<void> {
  const windows = page.locator('iframe');
  // A window's iframe loads lazily, as it nears the view, and axe reads nothing in one that has
  // not loaded.
  await windows.evaluateAll((all: HTMLIFrameElement[]) => {
    for (const iframe of all) iframe.loading = 'eager';
  });
  for (const window of await windows.all()) {
    await expect(window.contentFrame().locator('html[data-ready]')).toHaveCount(1, {
      timeout: WINDOWS_MS,
    });
  }
  // Content runs under a StickyActionBar by design (L-bar), so at the top of a long frame
  // whatever sits at the bar's edge is partly under it, and axe (target-size) calls it
  // obscured; which target that is changes with every string. Each bar's scroller is read
  // at its end instead, where its end padding keeps everything clear of the bar.
  await page.evaluate(() => {
    for (const bar of document.querySelectorAll('[data-sticky-bar]')) {
      const scroller = bar.closest<HTMLElement>('[data-scroller]');
      if (scroller) scroller.scrollTop = scroller.scrollHeight;
    }
  });
  await finishAnimations(page);
  // Legacy mode puts axe's script into every window before axe starts. The other mode does it
  // while axe reads the page on the same thread, and leaves out a window that takes over a
  // second. Without the ping, which has half a second, axe waits for each window's results.
  const axe = new AxeBuilder({ page }).options({ pingWaitTime: 0 }).setLegacyMode();
  if (rules) axe.withRules([...rules, IN_EVERY_WINDOW]);
  else axe.withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa', 'wcag22aa']);
  const { passes, violations, incomplete } = await axe.analyze();
  // axe does not say when it leaves a window out. One it did read has elements in the results,
  // each found through its iframe.
  const read = [...passes, ...violations, ...incomplete]
    .flatMap((rule) => rule.nodes)
    .filter((node) => node.target.length > 1)
    .map((node) => String(node.target[0]));
  const unread = await page.evaluate((selectors) => {
    const frames = selectors.map((selector) => document.querySelector(selector));
    return [...document.querySelectorAll('iframe')]
      .filter((iframe) => !frames.includes(iframe))
      .map((iframe) => iframe.title);
  }, read);
  expect(unread, 'windows axe did not read').toEqual([]);
  // axe reports an id once for the page and all its windows, so one used twice in a window goes
  // unsaid when another has it too: each window is asked about its own.
  for (const frame of page.frames().slice(1)) {
    const own = await frame.evaluate<AxeResults>("axe.run({ runOnly: ['duplicate-id-aria'] })");
    expect(named([...own.violations, ...own.incomplete]), frame.url()).toEqual([]);
  }
  // axe leaves what the whole-page rules find for a person to judge, so it is never among the
  // violations.
  const found = rules ? [...violations, ...incomplete] : violations;
  expect(named(found)).toEqual([]);
}
