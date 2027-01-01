import type { ComponentChildren, JSX } from 'preact';
import { useCallback, useEffect, useId, useLayoutEffect, useRef } from 'preact/hooks';
import { TOOLTIP_DELAY_MS } from '../tokens';
import { cx } from '../utils/cx';
import styles from './Tooltip.module.css';

/** Props for {@link Tooltip}. */
export interface TooltipProps {
  /**
   * The words, never anything interactive: the trigger's own name (an icon-only control), or
   * what the state in `lead` is for.
   */
  content: string;
  /**
   * The state a press on the trigger changes ("Low delay on"), strong, on a row over the words.
   * A press then shows the tooltip at once, with the new state, so a touch has it too.
   */
  lead?: string;
  /** The trigger: one focusable control. */
  children: ComponentChildren;
  /**
   * A class for the wrapper, so a context can re-point the tooltip's tokens: a NavItem sets
   * `--tip-shown: none` outside the narrow rail, where its words are on screen.
   */
  class?: string;
  /** The trigger fills its container's inline size (a NavItem). */
  block?: boolean;
  /** Beside the trigger, for one of a column's: above, it would cover the next (a NavItem). */
  beside?: boolean;
  /**
   * The id of what it stands above in place of the trigger, whose words it would cover there. It
   * ends where that element ends, and the element has `anchor-name: anchorName(id)`.
   */
  above?: string;
  /**
   * Shown from the start, until the pointer or focus leaves it or Esc: for the catalogue,
   * which draws the real tooltip without a hover. It is a manual popover then, so two can
   * be shown at once.
   */
  defaultOpen?: boolean;
}

const popoverKind = ((): 'hint' | 'manual' | null => {
  if (typeof document === 'undefined') return null;
  const probe = document.createElement('div');
  if (!('showPopover' in probe)) return null;
  probe.setAttribute('popover', 'hint');
  return probe.popover === 'hint' ? 'hint' : 'manual';
})();

/** Chrome 125 to 128 have anchors, but not `position-area`, which places the tip by one. */
const anchoring =
  typeof CSS !== 'undefined' && typeof CSS.supports === 'function'
    ? CSS.supports('position-area: block-start')
    : false;

/**
 * Names a tooltip's anchor from an element's id, as a CSS dashed ident.
 * @param id - The id, from useId
 * @returns The anchor name
 */
export function anchorName(id: string): string {
  return `--tip-${id.replace(/[^a-zA-Z0-9_-]/g, '')}`;
}

/**
 * A short label for an icon-only control (DESIGN.md A-tooltip): `popover="hint"`,
 * `role="tooltip"`, anchored above its trigger and flipped below at the edge, on the inverse
 * surface with the overlay shadow; `beside` anchors it at the trigger's inline end, and `above`
 * over something else. It shows after `TOOLTIP_DELAY_MS` of hover, or at once on keyboard focus;
 * it can be hovered, stays while hovered or focused, and Esc or a press elsewhere hides it
 * (WCAG 1.4.13). With a `lead` it says a toggle's state, and a press shows it at once.
 *
 * It repeats what the trigger already says, so it is `aria-hidden`: with a `lead`, the trigger's
 * own state and description have to say as much. Where anchor positioning is missing (the
 * desktop's WebKit floor) a small placer positions it.
 * @param props - Component props
 * @param props.content - The words
 * @param props.lead - The state over them
 * @param props.children - The trigger
 * @param props.class - A class for the wrapper
 * @param props.block - The trigger fills its container
 * @param props.beside - Beside the trigger, not above it
 * @param props.above - The id of what it stands above
 * @param props.defaultOpen - Shown from the start
 * @returns The trigger with its tooltip
 */
export function Tooltip({
  content,
  lead,
  children,
  class: className,
  block = false,
  beside = false,
  above,
  defaultOpen = false,
}: TooltipProps): JSX.Element {
  const anchor = anchorName(useId());
  const wrap = useRef<HTMLSpanElement>(null);
  const tip = useRef<HTMLSpanElement>(null);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const over = useRef({ trigger: false, tip: false, focus: false });

  const clear = (): void => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
  };

  const hide = useCallback((): void => {
    clear();
    const el = tip.current;
    if (!el?.hasAttribute('data-open')) return;
    if (!popoverKind) wrap.current?.append(el);
    else if (el.matches(':popover-open')) el.hidePopover();
    el.removeAttribute('data-open');
  }, []);

  const place = useCallback((): void => {
    const el = tip.current;
    const by = above ? document.getElementById(above) : wrap.current;
    if (anchoring || !el || !by) return;
    const box = by.getBoundingClientRect();
    const x = beside || above ? box.right : box.left + box.width / 2;
    el.style.setProperty('--tip-x', `${x}px`);
    el.style.setProperty('--tip-y', `${beside ? box.top + box.height / 2 : box.top}px`);
  }, [beside, above]);

  const show = useCallback((): void => {
    clear();
    const el = tip.current;
    if (!el) return;
    place();
    // Without popovers there is no top layer, and a scroller would cut it off: it goes to the
    // end of the shell while it is open.
    if (!popoverKind) el.closest('[data-scroller]')?.closest('[data-density]')?.append(el);
    else if (!el.matches(':popover-open')) el.showPopover();
    el.setAttribute('data-open', '');
  }, [place]);

  // The press that shows it can change how many rows the words under it take.
  useLayoutEffect(() => {
    if (above && tip.current?.hasAttribute('data-open')) place();
  });

  // By an anchor it moves with what it stands over; placed, it has to be moved as that scrolls.
  useEffect(() => {
    if (anchoring) return;
    const follow = (): void => {
      if (tip.current?.hasAttribute('data-open')) place();
    };
    window.addEventListener('scroll', follow, { capture: true, passive: true });
    return () => window.removeEventListener('scroll', follow, { capture: true });
  }, [place]);

  const maybeHide = (): void => {
    // Let the pointer cross from the trigger onto the tooltip without it closing.
    clear();
    timer.current = setTimeout(() => {
      const o = over.current;
      if (!o.trigger && !o.tip && !o.focus) hide();
    }, 100);
  };

  useEffect(() => {
    const onKey = (event: KeyboardEvent): void => {
      // An Esc that hides a shown tooltip is the tooltip's: nothing else acts on it (a Toast
      // would otherwise go with it, and its Undo).
      if (event.key === 'Escape' && tip.current?.hasAttribute('data-open')) {
        event.preventDefault();
        hide();
      }
    };
    // After a touch nothing leaves and nothing blurs, so what ends it is the next one elsewhere.
    const onPress = (event: PointerEvent): void => {
      if (!defaultOpen && !wrap.current?.contains(event.target as Node)) hide();
    };
    // Capture, so the tooltip hears Esc before anything listening on the document.
    document.addEventListener('keydown', onKey, true);
    document.addEventListener('pointerdown', onPress, true);
    return () => {
      document.removeEventListener('keydown', onKey, true);
      document.removeEventListener('pointerdown', onPress, true);
      hide();
    };
  }, [hide, defaultOpen]);

  useEffect(() => {
    if (defaultOpen) show();
  }, [defaultOpen, show]);

  const popover = popoverKind ? { popover: defaultOpen ? 'manual' : popoverKind } : {};

  return (
    <span
      ref={wrap}
      class={cx(styles.anchor, block && styles.block, className)}
      style={{ '--tip-anchor': anchor }}
      onPointerEnter={() => {
        over.current.trigger = true;
        clear();
        timer.current = setTimeout(show, TOOLTIP_DELAY_MS);
      }}
      onPointerLeave={() => {
        over.current.trigger = false;
        maybeHide();
      }}
      onFocusIn={(event) => {
        if ((event.target as Element).matches(':focus-visible')) {
          over.current.focus = true;
          show();
        }
      }}
      onClick={lead === undefined ? undefined : show}
      onFocusOut={() => {
        over.current.focus = false;
        hide();
      }}
    >
      {children}
      <span
        ref={tip}
        class={cx(styles.tip, beside && styles.beside, above && styles.above)}
        style={above && { '--tip-above': anchorName(above) }}
        role="tooltip"
        aria-hidden="true"
        {...popover}
        onPointerEnter={() => {
          over.current.tip = true;
          clear();
        }}
        onPointerLeave={() => {
          over.current.tip = false;
          maybeHide();
        }}
      >
        {lead && <strong class={styles.lead}>{lead}</strong>}
        {content}
      </span>
    </span>
  );
}
