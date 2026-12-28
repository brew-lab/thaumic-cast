/** The control the latest run of clicks began on. */
let began: Element | null = null;

/**
 * Drops a later click of a double-click that lands on another control than the first did, as
 * when a press puts something new under the pointer ("Cast this tab" gives way to Cast, or to a
 * room): it was not meant. Clicks that stay on one control all count. For the capture phase
 * of an app's outermost element, so that it covers every control.
 * @param event - The click
 */
export function keepClicksOnOneControl(event: MouseEvent): void {
  const target = event.target as Element;
  // A label's click is followed by one on its control: the same one, wherever it is.
  const control =
    target.closest('label')?.control ?? target.closest('button, a, summary') ?? target;
  // `detail` counts the clicks of a run; a key's click has 0.
  if (event.detail <= 1) {
    began = control;
  } else if (control !== began) {
    // Prevented too: stopping the event alone still ticks a label's checkbox.
    event.preventDefault();
    event.stopPropagation();
  }
}
