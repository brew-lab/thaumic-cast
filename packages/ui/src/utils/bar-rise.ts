import type { RefObject } from 'preact';
import { useLayoutEffect } from 'preact/hooks';

/** How far the bar's words rise over the page: every row of them but the last. */
const OVER = '--bar-over';

/** How much further the page scrolls for them, so that nothing stays covered. */
const REACH = '--bar-reach';

/**
 * Publishes how far a bar's words rise out of their line, on the shell (`data-bar-room`) that
 * holds the bar and the page. The page's reach follows them at once, but gives back only what
 * is out of view: a page scrolled into it would otherwise be moved as the words got shorter.
 * @param shell - The shell
 * @param line - The line, whose one child is the words
 */
function publish(shell: HTMLElement, line: HTMLElement): void {
  const height = (el: Element): number => el.getBoundingClientRect().height;
  const over = Math.max(0, height(line.firstElementChild!) - height(line));
  const page = shell.matches('[data-scroller]') ? shell : shell.querySelector('main')!;
  const had = parseFloat(shell.style.getPropertyValue(REACH)) || 0;
  const seen = page.scrollTop && page.scrollTop + page.clientHeight - (page.scrollHeight - had);
  shell.style.setProperty(OVER, `${over}px`);
  shell.style.setProperty(REACH, `${Math.max(over, Math.min(had, seen))}px`);
}

/**
 * Lets the words of a bar at the end of a page take more than one row and move nothing
 * (DESIGN.md L-bar). The bar keeps room for one (`--line-room`); the others rise over the end
 * of the page, on the bar's surface, and the page scrolls that much further. A bar with
 * something above its words sets no such room, and the words take their own.
 * @param ref - The line, whose one child is the words
 * @param there - The bar has a line
 */
export function useBarRise(ref: RefObject<HTMLElement>, there: boolean): void {
  // The words change with a render, and are measured before they are seen.
  useLayoutEffect(() => {
    const shell = ref.current?.closest<HTMLElement>('[data-bar-room]');
    if (shell) publish(shell, ref.current!);
  });
  useLayoutEffect(() => {
    const line = ref.current;
    const shell = line?.closest<HTMLElement>('[data-bar-room]');
    if (!line || !shell) return;
    // What changes with no render of the bar's: the window's width and the text's size, and the
    // line's room as a Toast comes or goes. In a frame of its own, as it resizes the bar, which
    // is measured too (StickyActionBar).
    let frame = 0;
    const observer = new ResizeObserver(() => {
      cancelAnimationFrame(frame);
      frame = requestAnimationFrame(() => publish(shell, line));
    });
    observer.observe(line);
    observer.observe(line.firstElementChild!);
    return () => {
      observer.disconnect();
      cancelAnimationFrame(frame);
      shell.style.removeProperty(OVER);
      shell.style.removeProperty(REACH);
    };
  }, [ref, there]);
}
