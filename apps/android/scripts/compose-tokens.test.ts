import { describe, expect, it } from 'bun:test';
import { hexToOklchCss } from '../../../packages/ui/scripts/oklch';
import { SEMANTIC_COLORS } from '../../../packages/ui/scripts/tokens.table';
import {
  APP_GLYPHS,
  argb,
  colorsXml,
  oklab,
  parseOklch,
  pathData,
  px,
  resolve,
  tokensKotlin,
} from './compose-tokens';

describe('lengths', () => {
  it('should turn rem into dp at 16 dp a rem, and keep px', () => {
    expect(px('0.625rem')).toBe(10);
    expect(px('1rem')).toBe(16);
    expect(px('2px')).toBe(2);
  });

  it('should reject anything else', () => {
    expect(() => px('1em')).toThrow();
    expect(() => px('calc(1rem + 2px)')).toThrow();
  });
});

describe('colours', () => {
  it('should read oklch() with and without alpha', () => {
    expect(parseOklch('oklch(50% 0.1 300)')).toEqual([0.5, 0.1, 300, 1]);
    expect(parseOklch('oklch(20% 0.02 290 / 40%)')).toEqual([0.2, 0.02, 290, 0.4]);
    expect(() => parseOklch('#ffffff')).toThrow();
  });

  it('should write opaque ARGB literals', () => {
    expect(argb(1, 0, 0, 1)).toBe('0xFFFFFFFF');
    expect(argb(0, 0, 0, 1)).toBe('0xFF000000');
    expect(argb(0, 0, 0, 0.5)).toBe('0x80000000');
  });

  it('should round-trip a token hex through the oklch() the CSS emits', () => {
    const ground = SEMANTIC_COLORS.tokens['ground'];
    if (typeof ground !== 'object') throw new Error('--ground is a light/dark pair');
    const [l, c, h] = parseOklch(hexToOklchCss(ground.light));
    expect(resolve('ground', 'light')).toBe(argb(l, c, h, 1));
    expect(resolve('ground', 'light')).toBe(`0xFF${ground.light.slice(1).toUpperCase()}`);
  });

  it('should follow var() references in the same theme', () => {
    for (const theme of ['light', 'dark'] as const) {
      // --ring-gap is var(--ground).
      expect(resolve('ring-gap', theme)).toBe(resolve('ground', theme));
    }
  });

  it("should keep the live gradient's ends in OKLab, unclipped", () => {
    // oklch(54% 0.22 350): a = 0.22 cos 350°, b = 0.22 sin 350°.
    expect(oklab('live-to', 'light')).toBe(
      'Color(0.54f, 0.2167f, -0.0382f, 1f, ColorSpaces.Oklab)',
    );
    expect(tokensKotlin()).toContain('const val DUR_DRIFT = 8000');
    // L-page: the column a tablet's page is capped to.
    expect(tokensKotlin()).toContain('val pageMax = 640.dp');
  });

  it('should reject a token that does not exist', () => {
    expect(() => resolve('no-such-token', 'light')).toThrow('--no-such-token');
  });
});

describe('outputs', () => {
  it('should write the window colours for each theme and one launcher icon pair', () => {
    const light = colorsXml('light');
    const dark = colorsXml('dark');
    expect(light).toContain('<color name="ds_ground">#');
    expect(dark).toContain('<color name="ds_ground">#');
    // The launcher icon does not follow the theme: its colours are in the default file only.
    expect(light).toContain('<color name="ds_icon_tile">#FF4B1D6B</color>');
    expect(light).toContain('<color name="ds_icon_mark">#FFE7D5FF</color>');
    expect(dark).not.toContain('ds_icon_');
    expect(light).toContain('<bool name="ds_light_bars">true</bool>');
    expect(dark).toContain('<bool name="ds_light_bars">false</bool>');
  });

  it('should write a Kotlin file in the theme package with both schemes and every glyph', () => {
    const kotlin = tokensKotlin();
    expect(kotlin).toContain('package com.thaumiccast.android.ui.theme');
    expect(kotlin).toContain('val LightDsColors = DsColors(');
    expect(kotlin).toContain('val DarkDsColors = DsColors(');
    for (const glyph of APP_GLYPHS) {
      const name = glyph.replace(/-(\w)/g, (_, ch: string) => ch.toUpperCase());
      expect(kotlin).toContain(`val ${name} = listOf(`);
    }
  });
});

describe('density', () => {
  it('should size controls and targets as the desktop density does, every target 44 dp', () => {
    const kotlin = tokensKotlin();
    expect(kotlin).toContain('val controlMd = 44.dp');
    expect(kotlin).toContain('val targetMin = 44.dp');
    expect(kotlin).toContain('val hitMin = 44.dp');
    expect(kotlin).toContain('val sizeBox = 20.dp');
    expect(kotlin).toContain('val sizeSwitchW = 48.dp');
    expect(kotlin).toContain('val sizeSwitchH = 28.dp');
  });
});

describe('glyphs', () => {
  it('should keep a path and draw a line as a path', () => {
    expect(pathData('g', 'path', { d: 'M1 2' })).toBe('M1 2');
    expect(pathData('g', 'line', { x1: '22', x2: '16', y1: '9', y2: '15' })).toBe('M22 9 16 15');
  });

  it('should draw a rect, rounded or not, as a closed path', () => {
    expect(pathData('g', 'rect', { x: '6', y: '6', width: '12', height: '12', rx: '1.5' })).toBe(
      'M7.5 6h9a1.5 1.5 0 0 1 1.5 1.5v9a1.5 1.5 0 0 1 -1.5 1.5h-9a1.5 1.5 0 0 1 -1.5 -1.5v-9a1.5 1.5 0 0 1 1.5 -1.5z',
    );
    expect(pathData('g', 'rect', { x: '1', y: '2', width: '3', height: '4' })).toBe('M1 2h3v4h-3z');
  });

  it('should draw a circle as two half-circle arcs', () => {
    expect(pathData('g', 'circle', { cx: '12', cy: '12', r: '10' })).toBe(
      'M2 12a10 10 0 1 0 20 0a10 10 0 1 0 -20 0z',
    );
  });

  it('should reject any other node', () => {
    expect(() => pathData('g', 'ellipse', { cx: '1', cy: '1', rx: '1', ry: '1' })).toThrow('g:');
  });
});
