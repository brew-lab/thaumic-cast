import type { ComponentChildren, JSX } from 'preact';
import { useId } from 'preact/hooks';
import { Icon } from '../Icon';
import { cx } from '../utils/cx';
import styles from './SettingsRow.module.css';

/** What a SettingsRow hands its control, so it is named and described by the row. */
export interface SettingsRowControl {
  /** The id of the row's visible name, for `aria-labelledby` on a control without a label. */
  labelId: string;
  /** The help, then the note, then the error. */
  'aria-describedby'?: string;
}

/** A control, or a function that is given the row's label id and description. */
type SettingsRowSlot = ComponentChildren | ((a11y: SettingsRowControl) => ComponentChildren);

/** Props for {@link SettingsRow}. */
export interface SettingsRowProps {
  /**
   * The setting's name. Leave it out when the control is a Switch: a Switch is drawn as a
   * row and carries its own name and description, and the SettingsRow then adds only the
   * note, the error and the detail slot.
   */
  label?: string;
  /** One or two lines on what the setting does. */
  help?: ComponentChildren;
  /** A note read at full strength: what it needs, or what locks it. */
  note?: ComponentChildren;
  /** The control at the row's end. Leave it out when `detail` is the row's one control. */
  control?: SettingsRowSlot;
  /**
   * How much room the control needs. narrow: a Switch, a Select of 15rem or less; wide:
   * anything wider (the SegmentedControl, a long Select), which stacks under the help in a
   * compact card and from 25rem shares the name's line when both fit (under the name when
   * not), the help in the label track as in every row; action: a Button, centred against the
   * label and the help.
   */
  controlWidth?: 'narrow' | 'wide' | 'action';
  /**
   * A control as wide as the row, under its words: a Slider. Under a Switch, the caller shows
   * it while the Switch is on.
   */
  detail?: SettingsRowSlot;
  /** Needs another setting: the name and help at 38 %, the note at full strength. */
  disabled?: boolean;
  /**
   * Set by an environment variable: the info glyph on the note, the name at full strength,
   * and the row `aria-disabled`. The caller disables the control natively; the note is text
   * in the row, read with it.
   */
  locked?: boolean;
  /** The row's error, after a save failed: "The settings were not saved. Try again." */
  error?: string;
}

/**
 * One setting (DESIGN.md M-setrow): a name, help, an optional note and the control. It is a
 * `card` container's child, so its layout follows the card: under 25rem the help runs under
 * the name and the control, from 25rem the help keeps out of the control's column, and from
 * 45rem it sits in a third column. A wide control stacks under the help in a compact card;
 * from 25rem it sits on the name's line, at the end, when both fit, with the help under it, out
 * of the control's column as in every row. The row never tints: hover, focus and press belong
 * to the control. A named row is a group named by its label, marked `aria-disabled` while it
 * needs another setting.
 * @param props - Component props
 * @param props.label - The setting's name
 * @param props.help - What it does
 * @param props.note - What it needs, or what locks it
 * @param props.control - The control
 * @param props.controlWidth - narrow, wide or action
 * @param props.detail - A control as wide as the row, under its words
 * @param props.disabled - Needs another setting
 * @param props.locked - Set by an environment variable
 * @param props.error - The row's error
 * @returns The row
 */
export function SettingsRow({
  label,
  help,
  note,
  control,
  controlWidth = 'narrow',
  detail,
  disabled = false,
  locked = false,
  error,
}: SettingsRowProps): JSX.Element {
  const id = useId();
  const labelId = `${id}-label`;
  const described = [help && `${id}-help`, note && `${id}-note`, error && `${id}-error`]
    .filter(Boolean)
    .join(' ');
  const a11y: SettingsRowControl = { labelId, 'aria-describedby': described || undefined };
  const slot = (content: SettingsRowSlot): ComponentChildren =>
    typeof content === 'function' ? content(a11y) : content;

  return (
    <div
      class={cx(
        styles.row,
        !label && styles.bare,
        disabled && styles.disabled,
        locked && styles.locked,
      )}
      data-width={control ? controlWidth : undefined}
      data-setrow=""
      role={label ? 'group' : undefined}
      aria-labelledby={label ? labelId : undefined}
      aria-disabled={label && (disabled || locked) ? 'true' : undefined}
    >
      <div class={styles.lead}>
        {label && (
          <p id={labelId} class={styles.label}>
            {label}
          </p>
        )}
        {control && (
          <div class={styles.control} data-settings-grid={label ? undefined : 'row'}>
            {slot(control)}
          </div>
        )}
      </div>
      {help && (
        <p id={`${id}-help`} class={styles.help}>
          {help}
        </p>
      )}
      {note && (
        <p id={`${id}-note`} class={styles.note}>
          {locked && (
            <span class={styles.glyph}>
              <Icon glyph="info" />
            </span>
          )}
          <span>{note}</span>
        </p>
      )}
      {error && (
        <p id={`${id}-error`} class={styles.error} data-tone="danger">
          <span class={styles.glyph}>
            <Icon glyph="danger" />
          </span>
          <span>{error}</span>
        </p>
      )}
      {detail && <div class={styles.detail}>{slot(detail)}</div>}
    </div>
  );
}
