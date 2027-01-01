import type { ComponentChildren, JSX } from 'preact';
import { useLayoutEffect, useRef } from 'preact/hooks';
import { Divider } from '../Divider';
import { useKeepInView } from '../utils/keep-in-view';
import styles from './StickyActionBar.module.css';

/** The custom property the bar publishes on its scroller: its own block size. */
export const OVERLAY_END = '--overlay-end';

/** Props for {@link StickyActionBar}. */
export interface StickyActionBarProps {
  /** The Toast, above the rest (one at a time). */
  toast?: ComponentChildren;
  /** What stays true a while and is to be seen wherever the page is scrolled: a Notice. */
  notice?: ComponentChildren;
  /** The actions: the CastBar, or the compact Wizard's Skip and Carry on. */
  children?: ComponentChildren;
}

/**
 * Finds the element that scrolls the bar's page: the nearest `[data-scroller]` (PopupShell),
 * else the document.
 * @param el - The bar
 * @returns The scroller
 */
export function scrollerOf(el: Element): HTMLElement {
  return (
    el.closest<HTMLElement>('[data-scroller]') ??
    (el.ownerDocument.scrollingElement as HTMLElement | null) ??
    el.ownerDocument.documentElement
  );
}

/**
 * The bar at the end of the one scroller (DESIGN.md L-bar): sticky to the end, on
 * `--surface`, at `--z-sticky`, holding the Toast, a Notice and then the actions. Without
 * actions it draws no surface: what it says sits on the page's ground. It measures itself
 * and publishes its block size as `--overlay-end` on its scroller, which sets
 * its end scroll padding to `--overlay-end` plus `--space-3`, so a focused
 * control is never under it (WCAG 2.4.11), nor is the setting whose use brought the Notice
 * (`useKeepInView`). Its hairline shows only while content runs under
 * it (a scroll-state query); where those are missing it is always shown. With nothing in it
 * (the options page, mostly) it stays mounted and is 0 tall, so the page's end padding
 * never comes and goes with it. The CastBar's line may take more than one row and moves
 * nothing: the bar keeps room for one, and rises over the page by the others (`useBarRise`).
 * @param props - Component props
 * @param props.toast - The Toast
 * @param props.notice - The Notice
 * @param props.children - The actions
 * @returns The bar
 */
export function StickyActionBar({ toast, notice, children }: StickyActionBarProps): JSX.Element {
  const ref = useRef<HTMLDivElement>(null);
  const noticed = Boolean(notice);
  // Measured afresh as a Notice opens: useKeepInView scrolls by it, before the observer tells.
  useLayoutEffect(() => {
    const el = ref.current!;
    const scroller = scrollerOf(el);
    const publish = (): void =>
      scroller.style.setProperty(OVERLAY_END, `${el.getBoundingClientRect().height}px`);
    publish();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(publish);
    observer.observe(el, { box: 'border-box' });
    return () => {
      observer.disconnect();
      scroller.style.removeProperty(OVERLAY_END);
    };
  }, [noticed]);
  useKeepInView(noticed);
  return (
    <div
      ref={ref}
      class={styles.bar}
      data-sticky-bar=""
      data-no-actions={children ? undefined : ''}
      data-empty={toast || notice || children ? undefined : ''}
      data-toast={toast ? '' : undefined}
    >
      <span class={styles.rule}>
        <Divider />
      </span>
      {toast}
      {notice}
      {children}
    </div>
  );
}
