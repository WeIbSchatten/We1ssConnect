import { useColorScheme } from 'react-native';

import { glass, glassCards, onGlass } from './glass';
import { PALETTES, type Palette } from './palettes';
import { useStore } from './store';

export type { Palette };

/** Onest (OFL, drawn with Cyrillic in mind) for headings, the connection state and numbers. */
export const FONT = {
  regular: 'Onest_400Regular',
  medium: 'Onest_500Medium',
  semibold: 'Onest_600SemiBold',
  bold: 'Onest_700Bold',
};

/** The chosen colour preset (Ocean by default, as in the We1ssBoard panel) in the chosen mode. */
export function usePalette(): Palette {
  const scheme = useColorScheme();
  const { theme, style, transparency } = useStore((s) => s.settings);
  const preset = PALETTES[style] ?? PALETTES.ocean;
  const mode = theme === 'system' ? (scheme === 'light' ? 'light' : 'dark') : theme;
  // Black is the point of AMOLED.
  if (mode === 'amoled') return preset.ultra;
  const palette = mode === 'light' ? preset.light : preset.dark;
  return glass && transparency ? onGlass(palette) : palette;
}

/** Whether the screen is light, for the status bar icons. */
export function useIsLight(): boolean {
  const scheme = useColorScheme();
  const theme = useStore((s) => s.settings.theme);
  return theme === 'light' || (theme === 'system' && scheme === 'light');
}

/** How glass cards should look, or nothing when the cards are not glass. */
export function useCardGlass(): 'light' | 'dark' | undefined {
  const light = useIsLight();
  const on = useStore((s) => s.settings.transparency && s.settings.theme !== 'amoled');
  return glassCards && on ? (light ? 'light' : 'dark') : undefined;
}
