import { useEffect, useLayoutEffect, useRef } from 'preact/hooks';
import { FOCUSABLE } from './focus';
import { prefersReducedMotion } from './motion';

/**
 * Keeps the setting just used in view when that opens a Notice at the page's end (DESIGN.md
 * L-bar): its row or its choice with the words, else the control alone. The scroller's end
 * padding says how much of the page the bar covers. A setting the user has scrolled out of sight
 * since is forgotten, so a Notice that opens for another reason never brings it back. It goes by
 * what was pressed or changed, as WebKit on macOS gives a pressed button no focus.
 * @param open - The Notice is there
 */
export function useKeepInView(open: boolean): void {
  const used = useRef<Element | null>(null);
  useEffect(() => {
    const note = (event: Event): void => {
      const target = event.target as Element;
      used.current = target.closest('label, [data-setrow]') ?? target.closest(FOCUSABLE);
    };
    // Only a scroll forgets it: a change above can push it out of sight as well.
    const scrolled = (): void => {
      if (!used.current) return;
      const { top, bottom } = used.current.getBoundingClientRect();
      if (bottom <= 0 || top >= window.innerHeight) used.current = null;
    };
    document.addEventListener('click', note, true);
    document.addEventListener('change', note, true);
    document.addEventListener('scroll', scrolled, true);
    return () => {
      document.removeEventListener('click', note, true);
      document.removeEventListener('change', note, true);
      document.removeEventListener('scroll', scrolled, true);
    };
  }, []);
  useLayoutEffect(() => {
    if (!open || !used.current?.isConnected) return;
    const behavior = prefersReducedMotion() ? 'auto' : 'smooth';
    used.current.scrollIntoView({ block: 'nearest', behavior });
  }, [open]);
}
