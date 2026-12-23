/**
 * Where focus goes on the Cast page (DESIGN.md C-casttile, L-desktop). When the focused control
 * goes away, focus lands on a cast's title or on the App select, where a second press stops,
 * removes, mutes and casts nothing. An action may name the place; else it is worked out from
 * what went.
 *
 * It listens as DesktopShell's focus keeper does and is set up before it, so it answers first:
 * the keeper would pick the next control, which can be Stop, the mute or Cast.
 */
import { useLayoutEffect } from 'preact/hooks';

/** The App select. */
export const APP_ID = 'cast-app';

/** "Cast another app". */
export const ANOTHER_ID = 'cast-another';

/** What each tile's id starts with. */
const TILE = 'cast-tile-';

/**
 * A tile's element id.
 * @param castId - The cast
 * @returns The id
 */
export const tileId = (castId: string): string => TILE + castId;

/** A place asked for. */
export interface FocusRequest {
  /** The App select, a cast's title, or "Cast another app". */
  to: 'app' | 'tile' | 'another';
  /** The cast, for a tile. */
  castId?: string;
  /** Take focus from a control that stays; otherwise only focus that was lost is moved. */
  take?: boolean;
  /** Put the App card at the page's top. */
  top?: boolean;
}

/** Where the control that had focus was. */
export interface FocusPlace {
  /** Its tile's id, or null outside the tiles. */
  tile: string | null;
  /** The ids of the tiles then, in order. */
  order: readonly string[];
  /** Above the tiles (a Notice, Ask again), and not in the picker, the Toast or the bar. */
  above: boolean;
}

/**
 * Where focus goes when the control that had it is gone and no action named a place.
 * @param was - Where the control was
 * @param tiles - The ids of the tiles there are now, in order
 * @param picker - The App select shows
 * @returns A tile's id for its title, 'app' for the App select, or null for neither
 */
export function nextPlace(
  was: FocusPlace,
  tiles: readonly string[],
  picker: boolean,
): string | null {
  const { tile, order, above } = was;
  const app = picker ? 'app' : null;
  if (tile) {
    const at = order.indexOf(tile);
    const near = [tile, ...order.slice(at + 1), ...order.slice(0, at).reverse()];
    return near.find((id) => tiles.includes(id)) ?? app;
  }
  const first = tiles[0] ?? null;
  return above ? (first ?? app) : (app ?? first);
}

let request: FocusRequest | null = null;

/**
 * Asks for focus to go somewhere once the page has drawn it.
 * @param next - Where, or null to drop what was asked
 */
export function askFocus(next: FocusRequest | null): void {
  request = next;
}

const scroller = (): HTMLElement | null => document.querySelector('main');

const appSelect = (): HTMLElement | null => document.getElementById(APP_ID);

const tileElements = (): HTMLElement[] => [
  ...document.querySelectorAll<HTMLElement>(`[id^="${TILE}"]`),
];

// A tile's title: a heading on a lone cast, else the disclosure that holds it.
const titleOf = (id: string): HTMLElement | null =>
  document.getElementById(id)?.querySelector<HTMLElement>('h3, button[aria-expanded]') ?? null;

const placeOf = ({ to, castId = '' }: FocusRequest): HTMLElement | null =>
  to === 'app'
    ? appSelect()
    : to === 'tile'
      ? titleOf(tileId(castId))
      : document.getElementById(ANOTHER_ID);

/** Puts the page back at its top once it is drawn, so what heads it is in view. */
export function showTop(): void {
  requestAnimationFrame(() => scroller()?.scrollTo({ top: 0, behavior: 'instant' }));
}

/**
 * Shows a whole tile, or its start when it is taller than the page.
 * @param id - The tile's element id
 */
function revealTile(id: string): void {
  const page = scroller();
  const tile = document.getElementById(id);
  if (!tile || !page) return;
  const tall = tile.getBoundingClientRect().height > page.clientHeight;
  if (tileElements().length === 1) page.scrollTo({ top: 0, behavior: 'instant' });
  else tile.scrollIntoView({ block: tall ? 'start' : 'nearest', behavior: 'instant' });
}

/**
 * Keeps the picker still on the screen while something above it goes: the focused control in
 * it, else its App select, is where it was once the page is drawn. Focus that had to move has
 * scrolled to its new place, which counts more.
 */
export function holdPlace(): void {
  const page = scroller();
  const active = document.activeElement;
  const held = active?.closest('[data-picker]') ? active : appSelect();
  if (!page || !held) return;
  const top = held.getBoundingClientRect().top;
  requestAnimationFrame(() => {
    if (!held.isConnected || document.activeElement !== active) return;
    page.scrollTop += held.getBoundingClientRect().top - top;
  });
}

/**
 * A start's tile has grown, and the bar with it: shows it whole again to the one who started it,
 * whose focus is still on its title.
 * @param castId - The cast
 */
export function showPlaying(castId: string): void {
  requestAnimationFrame(() => {
    const id = tileId(castId);
    const title = titleOf(id);
    if (title && document.activeElement === title) revealTile(id);
  });
}

const lost = (): boolean => {
  const active = document.activeElement;
  return !active || active === document.body || active === document.documentElement;
};

/** Keeps focus on the Cast page, for as long as the window is drawn. */
export function useCastFocus(): void {
  useLayoutEffect(() => {
    /** The control focused last, and where it was. */
    let held: (FocusPlace & { el: HTMLElement }) | null = null;

    const onFocusIn = ({ target }: FocusEvent): void => {
      // Focus that a key has moved on stays where it is.
      if (request && !request.take) request = null;
      held =
        target instanceof HTMLElement
          ? {
              el: target,
              tile: target.closest(`[id^="${TILE}"]`)?.id ?? null,
              order: tileElements().map((tile) => tile.id),
              above: Boolean(scroller()?.contains(target)) && !target.closest('[data-picker]'),
            }
          : null;
    };

    const focusAsked = ({ take, top, to, castId = '' }: FocusRequest, place: HTMLElement): void => {
      if (!take && !lost()) return;
      place.focus({ preventScroll: top || to === 'tile' });
      if (top) {
        place.closest('[data-picker]')?.scrollIntoView({ block: 'start', behavior: 'instant' });
      }
      if (to === 'tile') revealTile(tileId(castId));
    };

    const answer = (): void => {
      const tiles = tileElements().map((tile) => tile.id);
      const picker = appSelect() !== null;
      if (!picker && tiles.length === 0) return;
      const place = request && placeOf(request);
      if (request && place) {
        const asked = request;
        request = null;
        focusAsked(asked, place);
        return;
      }
      if (!held || held.el.isConnected || !lost()) return;
      const next = nextPlace(held, tiles, picker);
      if (!next) return;
      // In the tile that lost a row or a note, the user is looking already.
      const element = next === 'app' ? appSelect() : titleOf(next);
      element?.focus({ preventScroll: next === held.tile });
    };

    const observer = new MutationObserver(answer);
    document.addEventListener('focusin', onFocusIn);
    observer.observe(document.body, { childList: true, subtree: true });
    return () => {
      document.removeEventListener('focusin', onFocusIn);
      observer.disconnect();
    };
  }, []);
}
