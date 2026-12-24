import type { ComponentChildren, JSX } from 'preact';
import { Artwork } from '../Artwork';
import type { GlyphName } from '../Icon/glyphs';
import styles from './WizardStep.module.css';

/** Props for {@link WizardStep}. */
export interface WizardStepProps {
  /** The step's title, its `h2`: "The companion". */
  title: string;
  /** One line under the title: "The half that talks to the speakers". */
  subtitle?: string;
  /** The step's glyph, drawn as a disc Artwork (cast, monitor, speaker, check, puzzle…). */
  glyph?: GlyphName;
  /** The title's id; the Wizard names its dialog with it and finds it on a step change. An empty string gives none. */
  titleId?: string;
  /** The subtitle's id; the Wizard describes its dialog with it. An empty string gives none. */
  subtitleId?: string;
  /** The step's body: paragraphs (plain `<p>`, set in the step's type) and components. */
  children: ComponentChildren;
  /** A quieter line after the body: "* Over your own network…". */
  note?: string;
}

/**
 * One step of a Wizard (DESIGN.md M-wizardstep): a disc Artwork beside the step's `h2` and
 * subtitle, then the body. On a step change the Wizard moves focus to the `h2`.
 * @param props - Component props
 * @param props.title - The step's title
 * @param props.subtitle - A line under the title
 * @param props.glyph - The disc's glyph
 * @param props.titleId - The title's id
 * @param props.subtitleId - The subtitle's id
 * @param props.children - The body
 * @param props.note - A quieter last line
 * @returns The step
 */
export function WizardStep({
  title,
  subtitle,
  glyph,
  titleId = 'wizard-title',
  subtitleId = 'wizard-description',
  children,
  note,
}: WizardStepProps): JSX.Element {
  return (
    <div class={styles.step}>
      <div class={styles.header}>
        {glyph && <Artwork kind="disc" size="lg" glyph={glyph} />}
        <div class={styles.titles}>
          <h2 id={titleId || undefined} class={styles.title} tabIndex={-1}>
            {title}
          </h2>
          {subtitle && (
            <p id={subtitleId || undefined} class={styles.subtitle}>
              {subtitle}
            </p>
          )}
        </div>
      </div>
      <div class={styles.body}>
        {children}
        {note && <p class={styles.note}>{note}</p>}
      </div>
    </div>
  );
}
