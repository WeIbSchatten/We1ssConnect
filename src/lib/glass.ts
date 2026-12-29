import { isGlassEffectAPIAvailable, isLiquidGlassAvailable } from 'expo-glass-effect';
import { Platform } from 'react-native';
import { initial } from 'xray-vpn';

import type { Palette } from './palettes';

/** The window lies on Liquid Glass and shows the desktop (macOS 26 and newer). */
const glassWindow = initial?.glass === true;

/**
 * Cards and the tab bar are Liquid Glass (iOS 26 and newer). iOS lets no app show what is behind
 * it, so the glass lies on a drawing in the colours of the theme (components/Glass.tsx).
 */
export const glassCards = Platform.OS === 'ios' && isLiquidGlassAvailable() && isGlassEffectAPIAvailable();

export const glass = glassWindow || glassCards;

/** "#rrggbb" with an opacity from 0 to 1. */
export function fade(color: string, opacity: number): string {
  const [r, g, b] = [1, 3, 5].map((at) => parseInt(color.slice(at, at + 2), 16));
  return `rgba(${r}, ${g}, ${b}, ${opacity})`;
}

const made = new Map<Palette, Palette>();

/**
 * The palette for a page that lets the glass through. The page itself is clear, since its layers
 * lie on each other and would add up; what lies under it carries the one tint that keeps text
 * readable. The faintest text gets the stronger colour, and dialogs stay solid: they cover other text.
 */
export function onGlass(p: Palette): Palette {
  const known = made.get(p);
  if (known) return known;
  const next = { ...p, bg: 'transparent', surface: fade(p.surface, 0.55), surface2: fade(p.surface2, 0.6), text3: p.text2 };
  made.set(p, next);
  pages.set(next, glassCards ? p.bg : fade(p.bg, 0.5));
  return next;
}

const pages = new Map<Palette, string>();

/** What the page as a whole is painted with. */
export function pageColor(p: Palette): string {
  return pages.get(p) ?? p.bg;
}
