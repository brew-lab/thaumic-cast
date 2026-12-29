import type { JSX } from 'preact';
import { useEffect, useId, useRef, useState } from 'preact/hooks';
import { useAnnouncer } from '../Announcer';
import { Button } from '../Button';
import { NoticeLine } from '../NoticeLine';
import { cx } from '../utils/cx';
import styles from './CastBar.module.css';

/** The CastBar's failure line: the cast or the add did not start. */
export interface CastBarFailure {
  /** The lead: "The cast did not start". */
  lead: string;
  /** The shipped sentence after it. */
  text?: string;
  /** Dismisses it; Cast is the retry. */
  onDismiss: () => void;
}

/** Props for {@link CastBar}. */
export interface CastBarProps {
  /** The button's words: "Cast to 3 rooms", "Add 2 rooms", or "Cast" with none chosen. */
  label: string;
  /** Its name, where the words leave something out: "Add 2 rooms to {{title}}". */
  name?: string;
  /** Its busy words: "Starting…". */
  busyLabel: string;
  /** Starts the cast, or adds the rooms; busy until it settles. */
  onAction: () => Promise<unknown>;
  /** Cancel, before the button, where the rooms can be put away. */
  cancel?: {
    /** "Cancel". */
    label: string;
    /** Puts the rooms away. */
    onCancel: () => void;
  };
  /**
   * The polite line, in sentences (`castBarLines` in `@thaumic-cast/protocol` picks them), or
   * why the button is disabled. What it says changes by itself, so give it something to say
   * whenever the button can be pressed: its words then change in the place kept for them, and
   * neither Cast nor the rooms move. Without one there is no line and no space kept for it.
   */
  lines?: string[];
  /** A failure: a danger NoticeLine above the button, with X. */
  failure?: CastBarFailure;
  /** Disabled: nothing chosen, or not connected. */
  disabled?: boolean;
  /** The X's name ("Dismiss"). */
  dismissLabel?: string;
}

/**
 * Starts the cast, or adds rooms to one (DESIGN.md C-castbar). It sits after the rooms it acts
 * on: a failure line (danger NoticeLine with X, said urgently), then the polite line, which says
 * what the cast does, then the full-width md button, "Cast to {{count}} rooms", with Cancel
 * (outline) before it where the rooms can be put away. The line is always above the button, and
 * is said by the Announcer once per change, never by a live region. It describes the button too,
 * as a bar can come with its line already there, which is no change.
 *
 * From the press until the action settles the bar stays as it was pressed, but for its busy
 * words and a disabled Cancel, which would not take back what was asked for. A start changes
 * the casts, and what can be said of them, before it is answered.
 * @param props - Component props
 * @returns The bar's content
 */
export function CastBar(props: CastBarProps): JSX.Element {
  const { say } = useAnnouncer();
  const [pressed, setPressed] = useState<CastBarProps | null>(null);
  const { label, name, busyLabel, onAction, cancel, lines = [], disabled } = pressed ?? props;
  const { failure, dismissLabel } = props;

  const line = lines.join(' ');
  const lineId = useId();
  // A line that comes to a bar already drawn opens in place; one that comes with it is just
  // there. Drawn means seen in a frame: as the popup opens the bar is rendered more than once
  // before the first.
  const drawn = useRef(false);
  useEffect(() => {
    const frame = requestAnimationFrame(() => {
      drawn.current = true;
    });
    return () => cancelAnimationFrame(frame);
  }, []);
  // The longest line said for this choice (the button counts its rooms) keeps its place, laid
  // out unseen. The words say what other people do; were their place to shorten with them, a
  // list at its end would drop under the pointer.
  const longest = useRef({ label, line });
  if (longest.current.label !== label || longest.current.line.length < line.length) {
    longest.current = { label, line };
  }
  const said = useRef(line);
  useEffect(() => {
    if (said.current === line) return;
    said.current = line;
    if (line) say(line);
  }, [line, say]);

  const run = async (): Promise<void> => {
    setPressed(props);
    try {
      await onAction();
    } finally {
      setPressed(null);
    }
  };

  return (
    <div class={styles.bar}>
      {failure && (
        <NoticeLine
          tone="danger"
          lead={failure.lead}
          text={failure.text}
          onDismiss={failure.onDismiss}
          dismissLabel={dismissLabel}
          urgent
        />
      )}
      {line && (
        <p class={cx(styles.line, drawn.current && styles.opens)}>
          <span id={lineId}>{line}</span>
          <span class={styles.longest} aria-hidden="true">
            {longest.current.line}
          </span>
        </p>
      )}
      <div class={styles.actions}>
        {cancel && (
          <Button kind="outline" size="md" disabled={pressed !== null} onClick={cancel.onCancel}>
            {cancel.label}
          </Button>
        )}
        {/* One button with Cancel or without, so it keeps focus when Cancel comes or goes. */}
        <span class={styles.grow}>
          <Button
            kind="filled"
            size="md"
            icon={cancel ? 'plus' : 'cast'}
            fullWidth
            disabled={disabled}
            aria-label={name}
            aria-describedby={line ? lineId : undefined}
            onAction={run}
            labels={{ busy: busyLabel }}
          >
            {label}
          </Button>
        </span>
      </div>
    </div>
  );
}
