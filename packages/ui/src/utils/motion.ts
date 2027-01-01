/**
 * Whether the user asks for reduced motion, for a script that moves something.
 * @returns True when it should arrive at once
 */
export function prefersReducedMotion(): boolean {
  return typeof matchMedia === 'function' && matchMedia('(prefers-reduced-motion: reduce)').matches;
}
