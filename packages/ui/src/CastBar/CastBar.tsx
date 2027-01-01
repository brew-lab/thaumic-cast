import type { JSX } from 'preact';
import { useEffect, useId, useRef, useState } from 'preact/hooks';
import { useAnnouncer } from '../Announcer';
import { Button } from '../Button';
import { IconButton } from '../IconButton';
import { NoticeLine } from '../NoticeLine';
import { Tooltip, anchorName } from '../Tooltip';
import { useBarRise } from '../utils/bar-rise';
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

/** One choice for the cast about to start, fixed once it runs: low delay. */
export interface CastBarChoice {
  /** The button's name: "Low delay". */
  label: string;
  /** On or off. */
  checked: boolean;
  /** The state, over the hint's words: "Low delay on". */
  lead: string;
  /** What that state is for: "Best for video. Music may cut out." */
  text: string;
  /** Called with the new state. */
  onChange: (checked: boolean) => void;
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
  /** Cancel, an X before the button, where the rooms can be put away. */
  cancel?: {
    /** Its name: "Cancel". */
    label: string;
    /** Puts the rooms away. */
    onCancel: () => void;
  };
  /**
   * The polite line, in sentences (`castBarLines` in `@thaumic-cast/protocol` picks them), or
   * why the button is disabled. What it says changes by itself, so give it something to say
   * whenever the button can be pressed: its words then change in place, and neither Cast nor
   * the rooms move, however many rows they take. Without one there is no line.
   */
  lines?: string[];
  /** A choice for this cast, joined to the button's end. Its `lines` say it too while it is on. */
  choice?: CastBarChoice;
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
 * what the cast does, then the md button, "Cast to {{count}} rooms", as wide as the bar, with
 * Cancel (an outlined X) before it where the rooms can be put away. The line is always above the
 * button, and is said by the Announcer once per change, never by a live region. It describes the
 * button too, as a bar can come with its line already there, which is no change.
 *
 * A `choice` is a toggle joined to the button's end, filled as the button is while it is on. Its
 * hint stands over everything above the button, so it covers no words.
 *
 * From the press until the action settles the bar stays as it was pressed, the choice too, but
 * for its busy words and a disabled Cancel, which would not take back what was asked for. A
 * start changes the casts, and what can be said of them, before it is answered.
 * @param props - Component props
 * @returns The bar's content
 */
export function CastBar(props: CastBarProps): JSX.Element {
  const { say } = useAnnouncer();
  const [pressed, setPressed] = useState<CastBarProps | null>(null);
  const shown = pressed ?? props;
  const { label, name, busyLabel, onAction, cancel, lines = [], choice, disabled } = shown;
  const { failure, dismissLabel } = props;

  const line = lines.join(' ');
  const barId = useId();
  const lineId = `${barId}-line`;
  const hintId = `${barId}-hint`;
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
  const lineRef = useRef<HTMLParagraphElement>(null);
  useBarRise(lineRef, Boolean(line));
  const on = choice?.checked;
  const said = useRef({ line, on });
  useEffect(() => {
    const before = said.current;
    said.current = { line, on };
    // A press on the choice says its own new state, which is all it changes in the line.
    if (line && line !== before.line && on === before.on) say(line);
  }, [line, on, say]);

  const run = async (): Promise<void> => {
    setPressed(props);
    try {
      await onAction();
    } finally {
      setPressed(null);
    }
  };

  return (
    <div id={barId} class={styles.bar} style={{ 'anchor-name': anchorName(barId) }}>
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
        <p ref={lineRef} class={cx(styles.line, drawn.current && styles.opens)}>
          <span id={lineId} style={{ 'anchor-name': anchorName(lineId) }}>
            {line}
          </span>
        </p>
      )}
      <div class={styles.actions}>
        {cancel && (
          <IconButton
            glyph="x"
            kind="outline"
            size="lg"
            label={cancel.label}
            disabled={pressed !== null}
            tooltip
            onPress={cancel.onCancel}
          />
        )}
        {/* One button with Cancel or without, so it keeps focus when Cancel comes or goes. */}
        <span class={cx(styles.grow, choice && styles.joined)}>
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
          {choice && (
            <>
              <Tooltip
                class={styles.choice}
                lead={choice.lead}
                content={choice.text}
                // The rows of the line rise out of the bar; under a failure they are in it.
                above={line && !failure ? lineId : barId}
              >
                <IconButton
                  glyph="zap"
                  kind="tonal"
                  size="lg"
                  label={choice.label}
                  pressed={choice.checked}
                  held={pressed !== null}
                  disabled={disabled}
                  aria-describedby={hintId}
                  onPress={() => choice.onChange(!choice.checked)}
                />
              </Tooltip>
              <span id={hintId} hidden>
                {choice.text}
              </span>
            </>
          )}
        </span>
      </div>
    </div>
  );
}
