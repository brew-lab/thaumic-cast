/**
 * Writes the Compose theme from the design system's token table, so no colour or size is copied
 * by hand.
 *
 *   bun apps/android/scripts/compose-tokens.ts           # write
 *   bun apps/android/scripts/compose-tokens.ts --check   # fail when the output is stale
 *
 * It reads `packages/ui/scripts/tokens.table.ts` (and the glyphs from `packages/ui/src/Icon`)
 * and writes `ui/theme/Tokens.kt`: a light and a dark colour scheme (each `light-dark()` pair
 * split, `var()` references resolved per theme), the fixed space, radius, bevel, line, type,
 * motion, state and size steps as Dp, Sp, ms and fractions, and the path data of the glyphs the
 * app draws. Colours take the route the browser does: the table's hex becomes the `oklch()` that
 * `tokens.css` emits, which is converted back to sRGB here; `oklch()` values (the scrim) are
 * converted the same way.
 *
 * Fluid steps (`--space-5` up, `--text-4` up) take their minimum, the value at a 400 px
 * container: a phone is narrower than the ramp's start. The density tokens take the desktop's
 * values (`[data-density='desktop']`, as the desktop app and the options page): the app fills
 * a phone's screen as a window does, and the popup's 13 sp body and 36 dp controls read small
 * there. Every hit area is the desktop's `--hit-min`, 44, so touch (F-size) needs nothing more.
 *
 * It also writes `ds_colors.xml` in `res/values` and `res/values-night`, the colours Android
 * itself draws before Compose does: the window's ground, the tone of the system bars' icons, and
 * the launcher icon's tile and mark. Last, when writing, it copies Geist 600 into
 * `res/font` as TrueType (Android's font resources take TTF or OTF, not WOFF2), decompressed
 * with fontTools from the unmodified woff2 in packages/ui, and the font's OFL licence into the
 * app's assets, so the licence ships with the font. `--check` does not need fontTools.
 */
import { spawnSync } from 'node:child_process';
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs';
import { dirname, join, relative } from 'node:path';
import { GLYPHS } from '../../../packages/ui/src/Icon/glyphs';
import { hexToOklchCss, oklchToRgb } from '../../../packages/ui/scripts/oklch';
import {
  COMPONENT_PAIRS,
  DENSITY,
  LIVE,
  PLAIN,
  SEMANTIC_COLORS,
  SPACE_STEPS,
  STATUS_SETS,
  TRACKING,
  TYPE_STEPS,
  type ThemedToken,
  type TokenValue,
} from '../../../packages/ui/scripts/tokens.table';

const ROOT = join(import.meta.dir, '..');
const UI = join(ROOT, '../../packages/ui');
const OUT = join(ROOT, 'app/src/main/kotlin/com/thaumiccast/android/ui/theme/Tokens.kt');
const FONT_IN = join(UI, 'src/fonts/geist-600.woff2');
const FONT_OUT = join(ROOT, 'app/src/main/res/font/geist_semibold.ttf');
const OFL_OUT = join(ROOT, 'app/src/main/assets/licences/geist-OFL.txt');
const RES = join(ROOT, 'app/src/main/res');
const SELF = 'apps/android/scripts/compose-tokens.ts';

/** The glyphs the app draws. */
export const APP_GLYPHS = [
  'check',
  'warning',
  'volume',
  'volume-off',
  'stop',
  'plus',
  'chevron-down',
  'settings',
  'x',
  'info',
  'danger',
] as const;

/** A colour scheme. */
export type Theme = 'light' | 'dark';

/** Every colour token by name, light/dark pairs and plain values alike. */
const COLOR_TOKENS: Record<string, TokenValue> = {
  ...SEMANTIC_COLORS.tokens,
  ...COMPONENT_PAIRS.tokens,
  ...Object.fromEntries(
    Object.entries(STATUS_SETS).flatMap(([set, { container, on, ink }]) => [
      [`${set}-container`, container],
      [`on-${set}-container`, on],
      [`${set}-ink`, ink],
      // The glyph: the on-container colour in light, the ink in dark (DESIGN.md T-colour).
      [`${set}-glyph`, { light: on.light, dark: ink.dark }],
    ]),
  ),
};

/**
 * Converts one OKLCH colour to an opaque-or-not sRGB `0xAARRGGBB` literal.
 * @param l - Lightness, 0 to 1
 * @param c - Chroma
 * @param h - Hue in degrees
 * @param alpha - Alpha, 0 to 1
 * @returns The Kotlin `Color(0x…)` argument
 */
export function argb(l: number, c: number, h: number, alpha: number): string {
  const byte = (v: number): string =>
    Math.round(Math.min(1, Math.max(0, v)) * 255)
      .toString(16)
      .padStart(2, '0')
      .toUpperCase();
  return `0x${byte(alpha)}${oklchToRgb({ l, c, h }).map(byte).join('')}`;
}

/**
 * Parses an `oklch(L% C H)` or `oklch(L% C H / A%)` string.
 * @param css - The CSS colour
 * @returns Its lightness (0–1), chroma, hue and alpha (0–1)
 */
export function parseOklch(css: string): [number, number, number, number] {
  const m = /^oklch\(([\d.]+)%\s+([\d.]+)\s+([\d.]+)(?:\s*\/\s*([\d.]+)%)?\)$/.exec(css);
  if (!m) throw new Error(`Not an oklch() colour: ${css}`);
  const [, l, c, h, a] = m;
  return [Number(l) / 100, Number(c), Number(h), a === undefined ? 1 : Number(a) / 100];
}

/**
 * Resolves a colour token for one theme to a `Color(0x…)` argument: a hex goes through the
 * `oklch()` that tokens.css emits for it; `var()` follows the reference in the same theme.
 * @param name - The token name, without `--`
 * @param theme - Light or dark
 * @returns The ARGB literal
 */
export function resolve(name: string, theme: Theme): string {
  const token = COLOR_TOKENS[name];
  if (token === undefined) throw new Error(`No colour token --${name}`);
  const value = typeof token === 'string' ? token : (token as ThemedToken)[theme];
  const ref = /^var\(--([\w-]+)\)$/.exec(value);
  if (ref) return resolve(ref[1], theme);
  if (value === 'transparent') return '0x00000000';
  if (value.startsWith('#')) {
    const [l, c, h] = parseOklch(hexToOklchCss(value));
    return argb(l, c, h, 1);
  }
  const [l, c, h, a] = parseOklch(value);
  return argb(l, c, h, a);
}

/**
 * The live gradient's OKLCH ends, kept in OKLab: an sRGB literal would clip them before the hue
 * drift and the OKLCH ramp between them are worked out.
 */
const LIVE_ENDS = ['live-from', 'live-to'] as const;

/**
 * One end of the live gradient for one theme as an OKLab `Color(…)`.
 * @param name - `live-from` or `live-to`
 * @param theme - Light or dark
 * @returns The Kotlin `Color` expression
 */
export function oklab(name: (typeof LIVE_ENDS)[number], theme: Theme): string {
  const [l, c, h] = parseOklch((LIVE.tokens[name] as ThemedToken)[theme]);
  const rad = (h * Math.PI) / 180;
  const f = (n: number): string => `${num(n)}f`;
  return `Color(${f(l)}, ${f(c * Math.cos(rad))}, ${f(c * Math.sin(rad))}, 1f, ColorSpaces.Oklab)`;
}

/**
 * `on-surface-variant` → `onSurfaceVariant`.
 * @param name - A token name
 * @returns Its Kotlin name
 */
const camel = (name: string): string => name.replace(/-(\w)/g, (_, ch: string) => ch.toUpperCase());

/**
 * `0.625rem` → 10 (1rem = 16 dp), `2px` → 2.
 * @param value - A CSS length
 * @returns It in dp
 */
export function px(value: string): number {
  const rem = /^([\d.]+)rem$/.exec(value);
  if (rem) return Number(rem[1]) * 16;
  const raw = /^([\d.]+)px$/.exec(value);
  if (raw) return Number(raw[1]);
  throw new Error(`Not a rem or px length: ${value}`);
}

const num = (n: number): string => String(Number(n.toFixed(4)));

/**
 * The plain tokens of one PLAIN group.
 * @param title - The start of the group's title
 * @returns Its tokens
 */
function plain(title: string): Record<string, string> {
  const group = PLAIN.find((g) => g.title.startsWith(title));
  if (!group) throw new Error(`No token group "${title}"`);
  return group.tokens as Record<string, string>;
}

/**
 * A plain token's value, following `var()`.
 * @param name - The token name, without `--`
 * @returns Its value
 */
function plainValue(name: string): string {
  for (const group of PLAIN) {
    const v = group.tokens[name];
    if (typeof v === 'string') {
      const ref = /^var\(--([\w-]+)\)$/.exec(v);
      return ref ? plainValue(ref[1]) : v;
    }
  }
  throw new Error(`No plain token --${name}`);
}

/**
 * The colour roles and the light and dark schemes.
 * @returns The Kotlin source
 */
function colorsBlock(): string {
  const names = Object.keys(COLOR_TOKENS);
  const props = [
    ...names.map((n) => `    /** \`--${n}\`. */\n    val ${camel(n)}: Color,`),
    ...LIVE_ENDS.map(
      (n) =>
        `    /** \`--${n}\`, in OKLab (its chroma may lie outside sRGB). */\n    val ${camel(n)}: Color,`,
    ),
  ].join('\n');
  const scheme = (theme: Theme): string =>
    [
      ...names.map((n) => `    ${camel(n)} = Color(${resolve(n, theme)}),`),
      ...LIVE_ENDS.map((n) => `    ${camel(n)} = ${oklab(n, theme)},`),
    ].join('\n');
  return `/** One theme's colour roles, named as the CSS tokens are (DESIGN.md T-colour). */
@Immutable
data class DsColors(
${props}
)

/** The light theme. */
val LightDsColors = DsColors(
${scheme('light')}
)

/** The dark theme. */
val DarkDsColors = DsColors(
${scheme('dark')}
)`;
}

/**
 * One Kotlin object of Dp values.
 * @param name - The object's name
 * @param doc - Its KDoc
 * @param entries - CSS token names (with `--`) and their values in dp
 * @param kotlinName - The property name for a token
 * @returns The Kotlin source
 */
function dpObject(
  name: string,
  doc: string,
  entries: [string, number][],
  kotlinName: (css: string) => string = (css) => camel(css.replace(/^--/, '')),
): string {
  const body = entries.map(
    ([k, v]) => `    /** \`${k}\`. */\n    val ${kotlinName(k)} = ${num(v)}.dp`,
  );
  return `/** ${doc} */\nobject ${name} {\n${body.join('\n')}\n}`;
}

/**
 * The space, shape and size objects.
 * @returns The Kotlin source
 */
function sizesBlock(): string {
  const space: [string, number][] = SPACE_STEPS.map((s) => [`--space-${s.name}`, s.min]);
  const spaceKt = dpObject(
    'DsSpace',
    'T-space, in dp (fluid steps at their minimum).',
    space,
    (css) => css.replace('--space-', 's').replace('-', '_'),
  );
  const radii = Object.keys(plain('T-shape: radii')).filter((k) => k !== 'radius-full');
  const shapes: [string, number][] = [
    ...radii.map((k): [string, number] => [`--${k}`, px(plainValue(k))]),
    ...Object.keys(plain('T-shape: bevels')).map((k): [string, number] => [
      `--${k}`,
      px(plainValue(k)),
    ]),
    ...Object.entries(plain('T-shape: lines')).map(([k, v]): [string, number] => [`--${k}`, px(v)]),
  ];
  const sizeNames = [
    'icon-sm',
    'icon-md',
    'icon-lg',
    'size-badge',
    'size-dot-sm',
    'size-dot-md',
    'size-track',
    'size-handle-w',
    'size-handle-h',
    'size-art-md',
    'size-art-lg',
    'track-card',
    'page-max',
  ];
  const density = Object.entries(DENSITY)
    .filter(([, d]) => /rem$/.test(d.desktop))
    .map(([k, d]): [string, number] => [`--${k}`, px(d.desktop)]);
  // F-size: a touch target is never under 44 dp. The desktop density meets it on its own; if
  // the table ever lowered it, the app would need the coarse value back.
  if (px(DENSITY['hit-min'].desktop) < 44) throw new Error('--hit-min is under 44 dp on desktop');
  const sizes: [string, number][] = [
    ...sizeNames.map((k): [string, number] => [`--${k}`, px(plainValue(k))]),
    ...density,
  ];
  const ch = ['ch-volume'].map((k) => {
    const n = /^(\d+)ch$/.exec(plainValue(k))?.[1];
    if (n === undefined) throw new Error(`Not a ch length: --${k}`);
    return `    /** \`--${k}\`. */\n    const val ${k.replace(/-/g, '_').toUpperCase()} = ${n}`;
  });
  const chKt = `/** T-size's \`.num\` boxes, in \`ch\` (the width of that many zeros). */\nobject DsCh {\n${ch.join('\n')}\n}`;
  return [
    spaceKt,
    dpObject('DsShape', 'T-shape: radii, bevels (corner cut) and lines, in dp.', shapes),
    dpObject('DsSize', 'T-icon, T-size and T-target (desktop density), in dp.', sizes),
    chKt,
  ].join('\n\n');
}

/**
 * The type steps.
 * @returns The Kotlin source
 */
function typeBlock(): string {
  const steps = TYPE_STEPS.map((s, i) => {
    const leading = s.leading || Math.round((s.min + 6) / 2) * 2;
    return `    /** \`--text-${i + 1}\`${s.min === s.max ? '' : ' (fluid; its minimum)'}. */
    val text${i + 1} = DsTextStep(${num(s.min)}.sp, ${num(leading)}.sp, ${num(parseFloat(TRACKING[i]) || 0)}.em)`;
  });
  return `/** A type step: size, line height and Geist's tracking at that size (DESIGN.md T-type). */
@Immutable
data class DsTextStep(val size: TextUnit, val lineHeight: TextUnit, val tracking: TextUnit)

/** T-type steps in sp. Line heights from 14 sp up follow \`round(nearest, 1em + .375rem, .125rem)\`. */
object DsType {
${steps.join('\n')}
    /** \`--text-4-fixed\`: labels in fixed-height controls. */
    val text4Fixed = DsTextStep(14.sp, 20.sp, 0.em)
    /** \`--weight-body\`. */
    const val WEIGHT_BODY = ${plainValue('weight-body')}
    /** \`--weight-strong\` and \`--weight-head\`. */
    const val WEIGHT_STRONG = ${plainValue('weight-strong')}
}`;
}

/**
 * The springs Android moves by, critically damped (`DAMPING`), as stiffnesses (DESIGN.md
 * T-motion, §11 call 108): Android's own, as the web keeps its tweens. The times
 * are a critically damped step's, at 95% of the way and settled: within 1% of the way, or
 * within 0.4% (`PROGRESS_THRESHOLD`) for a progress, as the swap and the cast change run.
 */
const SPRINGS = `    /** Every spring's damping ratio: 1, so nothing overshoots (DESIGN.md T-motion). */
    const val DAMPING = 1f
    /** A press's layer: 95% at 77 ms, settled about 110 ms. */
    const val SPRING_PRESS = 3800f
    /** The bevel morph, a gesture given up, the Switch thumb and the Slider's handle: 95% at 127 ms, settled about 180 ms, 205 ms to 0.4%. */
    const val SPRING_FAST = 1400f
    /** A Button's change of state, the swap to Settings and the folds: 95% at 180 ms, settled to 0.4% about 290 ms. */
    const val SPRING_SPATIAL = 700f
    /** A cast starting or stopping: 95% at 237 ms, settled to 0.4% about 385 ms. */
    const val SPRING_CHANGE = 400f
    /** Colour changes and the check: 95% at 119 ms, settled about 165 ms. */
    const val SPRING_EFFECTS = 1600f
    /** The Switch thumb's damping ratio, with SPRING_FAST: the one spring that overshoots, by about 1.5% (A-switch). */
    const val DAMPING_THUMB = 0.8f`;

/**
 * The motion and state constants.
 * @returns The Kotlin source
 */
function motionBlock(): string {
  const ms = (k: string): number => {
    const m = /^(\d+)(m?s)$/.exec(plainValue(k));
    if (!m) throw new Error(`Not a duration: --${k}`);
    return Number(m[1]) * (m[2] === 's' ? 1000 : 1);
  };
  const bezier = (k: string): string => {
    const m = /^cubic-bezier\(([^)]+)\)$/.exec(plainValue(k));
    if (!m) throw new Error(`Not a cubic-bezier: --${k}`);
    return `CubicBezierEasing(${m[1]
      .split(',')
      .map((n) => `${Number(n)}f`)
      .join(', ')})`;
  };
  const pct = (k: string): string => `${Number(plainValue(k).replace('%', '')) / 100}f`;
  return `/** T-motion and T-state. */
object DsMotion {
    /** \`--dur-fast\`: a quick change of size (the Slider's handle narrowing), in ms. */
    const val DUR_FAST = ${ms('dur-fast')}
    /** \`--dur-effects\`: colour and layer changes, in ms. */
    const val DUR_EFFECTS = ${ms('dur-effects')}
    /** \`--dur-spatial\`: the Switch thumb's slide, in ms. */
    const val DUR_SPATIAL = ${ms('dur-spatial')}
    /** \`--dur-shape\`: the bevel morph, in ms. */
    const val DUR_SHAPE = ${ms('dur-shape')}
    /** \`--dur-change\`: a change of state that fades (a check), in ms. */
    const val DUR_CHANGE = ${ms('dur-change')}
    /** \`--dur-stagger\`: the step between rows arriving together, in ms. */
    const val DUR_STAGGER = ${ms('dur-stagger')}
    /** \`--dur-step\`: one step of the Clacks' walk, in ms. */
    const val DUR_STEP = ${ms('dur-step')}
    /** \`--dur-fade-step\`: one step of the Clacks' fade under reduced motion, in ms. */
    const val DUR_FADE_STEP = ${ms('dur-fade-step')}
    /** \`--dur-drift\`: one way of the live gradient's hue drift, in ms. */
    const val DUR_DRIFT = ${ms('dur-drift')}
    /** \`--live-drift-from\`: where the live gradient's hue drift starts, in degrees (it ends at 0). */
    const val LIVE_DRIFT_FROM = ${Number(LIVE.tokens['live-drift-from'])}f
    /** \`--ease-effects\`. */
    val easeEffects = ${bezier('ease-effects')}
    /** \`--ease-spatial\`, which overshoots: the Switch thumb's slide. */
    val easeSpatial = ${bezier('ease-spatial')}
${SPRINGS}
    /** \`--layer-hover\`. */
    const val LAYER_HOVER = ${pct('layer-hover')}
    /** \`--layer-focus\`. */
    const val LAYER_FOCUS = ${pct('layer-focus')}
    /** \`--layer-press\`. */
    const val LAYER_PRESS = ${pct('layer-press')}
    /** \`--disabled-ink\`. */
    const val DISABLED_INK = ${pct('disabled-ink')}
    /** \`--disabled-fill\`. */
    const val DISABLED_FILL = ${pct('disabled-fill')}
    /** \`--clack-dim\`: a shut Clacks shutter's opacity. */
    const val CLACK_DIM = ${pct('clack-dim')}
    /** \`--clack-shut\`: a shut md shutter's height, as a scale. */
    const val CLACK_SHUT = ${plainValue('clack-shut')}f
    /** \`--icon-stroke\`, in viewBox units. */
    const val ICON_STROKE = ${plainValue('icon-stroke')}f
}`;
}

/**
 * One glyph node as SVG path data: a `path` as it is, a `line`, a `circle` or a `rect` (with an
 * optional `rx`) as the path that draws it.
 * @param glyph - The glyph's name, for the error
 * @param tag - The node's element
 * @param attrs - Its attributes
 * @returns The path data
 */
export function pathData(
  glyph: string,
  tag: string,
  attrs: Readonly<Record<string, string>>,
): string {
  if (tag === 'path' && attrs.d !== undefined) return attrs.d;
  if (tag === 'line') {
    const { x1, y1, x2, y2 } = attrs;
    if ([x1, y1, x2, y2].every((v) => v !== undefined)) return `M${x1} ${y1} ${x2} ${y2}`;
  }
  if (tag === 'circle') {
    const [cx, cy, r] = [attrs.cx, attrs.cy, attrs.r].map(Number);
    // Two half-circle arcs: one arc cannot end where it starts.
    if ([cx, cy, r].every((v) => Number.isFinite(v))) {
      return `M${cx! - r!} ${cy}a${r} ${r} 0 1 0 ${2 * r!} 0a${r} ${r} 0 1 0 ${-2 * r!} 0z`;
    }
  }
  if (tag === 'rect') {
    const [x, y, w, h] = [attrs.x, attrs.y, attrs.width, attrs.height].map(Number);
    const r = Math.min(Number(attrs.rx ?? 0), w! / 2, h! / 2);
    if ([x, y, w, h, r].every((v) => Number.isFinite(v))) {
      if (r === 0) return `M${x} ${y}h${w}v${h}h${-w!}z`;
      const arc = (dx: number, dy: number): string => `a${r} ${r} 0 0 1 ${dx} ${dy}`;
      return (
        `M${x! + r} ${y}h${w! - 2 * r}${arc(r, r)}v${h! - 2 * r}${arc(-r, r)}` +
        `h${-(w! - 2 * r)}${arc(-r, -r)}v${-(h! - 2 * r)}${arc(r, -r)}z`
      );
    }
  }
  throw new Error(`${glyph}: only paths, lines, circles and rects are ported`);
}

/**
 * The app's glyph path data.
 * @returns The Kotlin source
 */
function glyphBlock(): string {
  const entries = APP_GLYPHS.map((name) => {
    const glyph = GLYPHS[name] as {
      filled?: boolean;
      nodes: readonly (readonly [string, Readonly<Record<string, string>>])[];
    };
    const paths = glyph.nodes.map(([tag, attrs]) => `"${pathData(name, tag, attrs)}"`);
    const doc = glyph.filled
      ? `packages/ui's \`${name}\`, filled: draw it with \`filled = true\`.`
      : `Lucide \`${name}\` (ISC), as packages/ui draws it.`;
    return `    /** ${doc} */\n    val ${camel(name)} = listOf(${paths.join(', ')})`;
  });
  return `/** SVG path data of the glyphs the app draws, on a 24-unit grid, stroked (DESIGN.md F-icons). */
object DsGlyphs {
${entries.join('\n')}
}`;
}

/**
 * The whole of `Tokens.kt`.
 * @returns The Kotlin source
 */
export function tokensKotlin(): string {
  return `// Generated by ${SELF} from packages/ui/scripts/tokens.table.ts.
// Do not edit: run \`bun ${SELF}\`.
package com.thaumiccast.android.ui.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.colorspace.ColorSpaces
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp

${colorsBlock()}

${sizesBlock()}

${typeBlock()}

${motionBlock()}

${glyphBlock()}
`;
}

/**
 * The launcher icon's tile and mark (DESIGN.md §11 call 95): an Android adaptive icon always sits
 * on a tile, so the mark is the light `--primary` on the light `--primary-container`. One pair for
 * both themes, as an app icon does not follow the theme.
 * @returns The tile and mark as `#AARRGGBB`
 */
function iconColors(): { tile: string; mark: string } {
  const light = (name: string): string => `#${resolve(name, 'light').slice(2)}`;
  return { tile: light('primary-container'), mark: light('primary') };
}

/**
 * The colours Android draws before Compose does, for one theme: the window's ground and whether
 * the system bars' icons are dark; in the light (default) file also the launcher icon's tile and
 * mark, which no theme overrides.
 * @param theme - Light or dark
 * @returns The XML
 */
export function colorsXml(theme: Theme): string {
  const color = (name: string): string => `#${resolve(name, theme).slice(2)}`;
  const icon = iconColors();
  const iconXml =
    theme === 'light'
      ? `
    <!-- The launcher icon's tile, the light primary-container token, in either theme. -->
    <color name="ds_icon_tile">${icon.tile}</color>
    <!-- The launcher icon's mark, the light primary token, in either theme. -->
    <color name="ds_icon_mark">${icon.mark}</color>`
      : '';
  return `<?xml version="1.0" encoding="utf-8"?>
<!-- Generated by ${SELF} from packages/ui/scripts/tokens.table.ts. Do not edit. -->
<resources>
    <!-- The ground token, ${theme}. -->
    <color name="ds_ground">${color('ground')}</color>${iconXml}
    <!-- ${theme === 'light' ? 'Dark' : 'Light'} system bar icons on the ${theme} ground. -->
    <bool name="ds_light_bars">${theme === 'light'}</bool>
</resources>
`;
}

/** Writes the outputs, or with `--check` fails when one is stale. */
function main(): void {
  const outputs: [string, string][] = [
    [OUT, tokensKotlin()],
    [join(RES, 'values/ds_colors.xml'), colorsXml('light')],
    [join(RES, 'values-night/ds_colors.xml'), colorsXml('dark')],
  ];
  if (process.argv.includes('--check')) {
    const stale = outputs.filter(
      ([file, text]) => !existsSync(file) || readFileSync(file, 'utf8') !== text,
    );
    for (const [file] of stale) console.error(`${relative(ROOT, file)} is out of date`);
    if (!existsSync(FONT_OUT) || !existsSync(OFL_OUT)) {
      console.error('the Geist font or its licence is missing');
      stale.push(['', '']);
    }
    if (stale.length > 0) {
      console.error(`run bun ${SELF}`);
      process.exit(1);
    }
    return;
  }
  for (const [file, text] of outputs) {
    mkdirSync(dirname(file), { recursive: true });
    writeFileSync(file, text);
  }
  mkdirSync(dirname(FONT_OUT), { recursive: true });
  const font = spawnSync('fonttools', ['ttLib.woff2', 'decompress', FONT_IN, '-o', FONT_OUT], {
    stdio: 'inherit',
  });
  if (font.status !== 0) throw new Error('fontTools (with brotli) is needed to decompress Geist');
  mkdirSync(dirname(OFL_OUT), { recursive: true });
  copyFileSync(join(UI, 'src/fonts/OFL.txt'), OFL_OUT);
}

if (import.meta.main) main();
