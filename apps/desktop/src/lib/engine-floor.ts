/**
 * The desktop's WebKit floor (packages/ui/DESIGN.md §10, the floors): Safari 16.4 on macOS,
 * WebKitGTK 2.44 on Linux. The design system writes no fallback for `color-mix()` (16.2) or
 * `@property` and `lh` (16.4), so an older engine draws a broken window.
 *
 * macOS 12 and 13 shipped older engines and reach the floor only through Safari updates
 * (Monterey up to Safari 17.6), which `minimumSystemVersion` cannot ask for. This check turns
 * the missing update into a message instead of a broken window.
 */

/**
 * A `CSS.supports()` with the two-argument form, so tests can stand in for the engine.
 */
export interface SupportsCheck {
  (property: string, value: string): boolean;
}

/**
 * Whether the engine has what the design system relies on without a fallback.
 * `lh` stands in for `@property` too: both arrived in Safari 16.4.
 * @param supports - The engine's CSS.supports (defaults to the page's)
 * @returns True if the engine is at or above the floor
 */
export function meetsEngineFloor(
  supports: SupportsCheck = (property, value) => CSS.supports(property, value),
): boolean {
  return supports('color', 'color-mix(in srgb, red, blue)') && supports('block-size', '1lh');
}
