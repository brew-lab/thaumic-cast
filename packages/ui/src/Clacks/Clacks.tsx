import type { JSX } from 'preact';
import { useLayoutEffect, useRef } from 'preact/hooks';
import { cx, dataAttributes, type DataAttributes } from '../utils/cx';
import { CLACKS_PATH } from './snake';
import styles from './Clacks.module.css';

/** Props for {@link Clacks}. */
export interface ClacksProps extends DataAttributes {
  /** Working walks three open shutters along the snake; answered lights all eight. */
  state?: 'working' | 'answered';
  /**
   * sm fits an icon slot (a Button, an IconButton, a Switch thumb, a Badge, StatusDot
   * checking); md stands beside words, sized by the density.
   */
  size?: 'sm' | 'md';
}

/**
 * Puts shutter animations on the document's clock (§11 call 108): each starts at the
 * timeline's zero, so every Clacks on the page steps on the same frames, in phase, and one
 * that appears joins the walk where it is rather than starting it again. Only the start time
 * moves, so the walk still runs off the main thread.
 * @param animations - The shutters' animations
 */
function onDocumentClock(animations: Animation[]): void {
  for (const animation of animations) animation.startTime = 0;
}

/**
 * The only busy indicator (DESIGN.md A-clacks): eight shutters, four by two. Working walks
 * three open shutters along the snake path, one step per `--dur-step`; answered lights all
 * eight in `--success-ink`. Under reduced motion the shutters fade instead of walking. Every
 * Clacks on the page steps on one clock, the document's. It is decorative: always show it
 * with words, which carry the meaning.
 * @param props - Component props
 * @param props.state - Working or answered
 * @param props.size - sm for an icon slot, md beside words
 * @returns The shutters
 */
export function Clacks({ state = 'working', size = 'md', ...rest }: ClacksProps): JSX.Element {
  const ref = useRef<HTMLSpanElement>(null);
  // Before the first frame, so a Clacks never draws a step off the clock. A walk the styles
  // start later (answered back to working, reduced motion turned on) is caught as it starts.
  useLayoutEffect(() => {
    if (ref.current?.getAnimations) onDocumentClock(ref.current.getAnimations({ subtree: true }));
  }, [state]);
  return (
    <span
      ref={ref}
      class={cx(styles.clacks, styles[size], state === 'answered' && styles.answered)}
      data-tone={state === 'answered' ? 'success' : undefined}
      aria-hidden="true"
      onAnimationStart={(event) => onDocumentClock((event.target as Element).getAnimations())}
      {...dataAttributes(rest)}
    >
      {CLACKS_PATH.map((_, i) => (
        // The DOM index, for engines without sibling-index(); the CSS turns it into the walk.
        <span key={i} class={styles.shutter} style={{ '--i': i + 1 }} />
      ))}
    </span>
  );
}
