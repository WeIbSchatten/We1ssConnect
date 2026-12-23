// The colour presets of the We1ssBoard panel, a little brighter for a small screen.
export type StylePreset = 'mono' | 'pastel' | 'ocean' | 'emerald';
export const STYLE_PRESETS: StylePreset[] = ['mono', 'pastel', 'ocean', 'emerald'];

export interface Palette {
  bg: string;
  surface: string;
  surface2: string;
  elevated: string;
  border: string;
  borderStrong: string;
  text: string;
  text2: string;
  text3: string;
  accent: string;
  accentHover: string;
  accentActive: string;
  onAccent: string;
  accentSoft: string;
  success: string;
  warning: string;
  error: string;
  info: string;
  chart: [string, string, string];
}

const DARK: Palette = {
  bg: '#0a0a0a',
  surface: '#161616',
  surface2: '#202020',
  elevated: '#1e1e1e',
  border: 'rgba(255, 255, 255, 0.08)',
  borderStrong: 'rgba(255, 255, 255, 0.14)',
  text: '#ffffff',
  text2: '#c2c2c2',
  text3: '#9c9c9c',
  accent: '#ffffff',
  accentHover: '#ffffff',
  accentActive: '#dedede',
  onAccent: '#0a0a0a',
  accentSoft: 'rgba(255, 255, 255, 0.11)',
  success: '#7fe3ab',
  warning: '#f3c76b',
  error: '#ff8080',
  info: '#a9c9f5',
  chart: ['#ffffff', '#9db8db', '#e2b86b'],
};

const ULTRA: Palette = {
  ...DARK,
  bg: '#000000',
  surface: '#0a0a0a',
  surface2: '#111111',
  elevated: '#0f0f0f',
  border: 'rgba(255, 255, 255, 0.07)',
  borderStrong: 'rgba(255, 255, 255, 0.12)',
};

const LIGHT: Palette = {
  bg: '#f3f3f2',
  surface: '#ffffff',
  surface2: '#f4f4f3',
  elevated: '#ffffff',
  border: 'rgba(0, 0, 0, 0.08)',
  borderStrong: 'rgba(0, 0, 0, 0.15)',
  text: '#111111',
  text2: '#4d4d4d',
  text3: '#666666',
  accent: '#111111',
  accentHover: '#2b2b2b',
  accentActive: '#000000',
  onAccent: '#ffffff',
  accentSoft: 'rgba(0, 0, 0, 0.05)',
  success: '#16864a',
  warning: '#965f08',
  error: '#c8332b',
  info: '#2a67a3',
  chart: ['#111111', '#33608f', '#8a5a10'],
};

// Pastel: lemon / pink / lilac / navy on near-black graphite or lavender paper.
const PASTEL_DARK: Palette = {
  bg: '#0b0b0d',
  surface: '#1c1b21',
  surface2: '#27262e',
  elevated: '#23222a',
  border: 'rgba(255, 255, 255, 0.07)',
  borderStrong: 'rgba(255, 255, 255, 0.13)',
  text: '#f4f3fa',
  text2: '#c9c7de',
  text3: '#a09eb8',
  accent: '#b5afff',
  accentHover: '#c8c4ff',
  accentActive: '#a099f7',
  onAccent: '#16163a',
  accentSoft: 'rgba(181, 175, 255, 0.18)',
  success: '#93ecb9',
  warning: '#fbffa1',
  error: '#ff93a8',
  info: '#b0c8ff',
  chart: ['#b5afff', '#f6d5ee', '#f8ffa1'],
};

const PASTEL_ULTRA: Palette = {
  ...PASTEL_DARK,
  bg: '#000000',
  surface: '#111113',
  surface2: '#18181b',
  elevated: '#151518',
  border: 'rgba(255, 255, 255, 0.07)',
  borderStrong: 'rgba(255, 255, 255, 0.12)',
};

const PASTEL_LIGHT: Palette = {
  bg: '#f4f3fb',
  surface: '#ffffff',
  surface2: '#efeef9',
  elevated: '#ffffff',
  border: 'rgba(36, 49, 107, 0.10)',
  borderStrong: 'rgba(36, 49, 107, 0.18)',
  text: '#16163a',
  text2: '#45456a',
  text3: '#5e5e80',
  accent: '#4a45c9',
  accentHover: '#5a55dd',
  accentActive: '#3a35ad',
  onAccent: '#ffffff',
  accentSoft: 'rgba(120, 112, 246, 0.18)',
  success: '#16864a',
  warning: '#7d6a00',
  error: '#c8325a',
  info: '#3f57c9',
  chart: ['#4a45c9', '#8b84ee', '#c25a9f'],
};

// Ocean: a clear blue accent on blue-tinted graphite or cool paper.
const OCEAN_DARK: Palette = {
  bg: '#0a0d14',
  surface: '#131a28',
  surface2: '#1c2536',
  elevated: '#182030',
  border: 'rgba(148, 180, 255, 0.08)',
  borderStrong: 'rgba(148, 180, 255, 0.15)',
  text: '#eef2fa',
  text2: '#b9c4da',
  text3: '#94a1ba',
  accent: '#3b80ff',
  accentHover: '#5a96ff',
  accentActive: '#2a6cf0',
  onAccent: '#ffffff',
  accentSoft: 'rgba(59, 128, 255, 0.2)',
  success: '#72e2ab',
  warning: '#f5c869',
  error: '#ff8080',
  info: '#8bbaff',
  chart: ['#3b80ff', '#7fb0ff', '#e8bd6a'],
};

const OCEAN_ULTRA: Palette = {
  ...OCEAN_DARK,
  bg: '#000000',
  surface: '#080b12',
  surface2: '#0e131c',
  elevated: '#0b1018',
  border: 'rgba(148, 180, 255, 0.07)',
  borderStrong: 'rgba(148, 180, 255, 0.13)',
};

const OCEAN_LIGHT: Palette = {
  bg: '#f2f5fb',
  surface: '#ffffff',
  surface2: '#eef2fa',
  elevated: '#ffffff',
  border: 'rgba(20, 40, 90, 0.09)',
  borderStrong: 'rgba(20, 40, 90, 0.16)',
  text: '#0e1a33',
  text2: '#3f4d68',
  text3: '#5b6884',
  accent: '#1763eb',
  accentHover: '#2f76f7',
  accentActive: '#1251c4',
  onAccent: '#ffffff',
  accentSoft: 'rgba(23, 99, 235, 0.12)',
  success: '#16864a',
  warning: '#965f08',
  error: '#c8332b',
  info: '#1763eb',
  chart: ['#1763eb', '#5f8fe6', '#8a5a10'],
};

// Emerald: a fresh green accent on green-tinted graphite or mint paper.
const EMERALD_DARK: Palette = {
  bg: '#090c0b',
  surface: '#131a17',
  surface2: '#1b2521',
  elevated: '#18201c',
  border: 'rgba(160, 255, 210, 0.07)',
  borderStrong: 'rgba(160, 255, 210, 0.14)',
  text: '#edf5f1',
  text2: '#b8cac1',
  text3: '#94a79e',
  accent: '#38e5a5',
  accentHover: '#5cf0ba',
  accentActive: '#22c68c',
  onAccent: '#04140d',
  accentSoft: 'rgba(56, 229, 165, 0.18)',
  success: '#38e5a5',
  warning: '#f5cb68',
  error: '#ff8080',
  info: '#97c8f2',
  chart: ['#38e5a5', '#8ab8e0', '#e8c06a'],
};

const EMERALD_ULTRA: Palette = {
  ...EMERALD_DARK,
  bg: '#000000',
  surface: '#080b0a',
  surface2: '#0e1311',
  elevated: '#0b0f0d',
  border: 'rgba(160, 255, 210, 0.06)',
  borderStrong: 'rgba(160, 255, 210, 0.12)',
};

const EMERALD_LIGHT: Palette = {
  bg: '#f2f6f4',
  surface: '#ffffff',
  surface2: '#edf3f0',
  elevated: '#ffffff',
  border: 'rgba(10, 60, 40, 0.09)',
  borderStrong: 'rgba(10, 60, 40, 0.16)',
  text: '#0c1f17',
  text2: '#3d5249',
  text3: '#586c63',
  accent: '#08835a',
  accentHover: '#0b996a',
  accentActive: '#066c4a',
  onAccent: '#ffffff',
  accentSoft: 'rgba(8, 131, 90, 0.12)',
  success: '#16864a',
  warning: '#965f08',
  error: '#c8332b',
  info: '#2a70a3',
  chart: ['#08835a', '#4fae8a', '#8a5a10'],
};

export const PALETTES: Record<StylePreset, { dark: Palette; ultra: Palette; light: Palette }> = {
  mono: { dark: DARK, ultra: ULTRA, light: LIGHT },
  pastel: { dark: PASTEL_DARK, ultra: PASTEL_ULTRA, light: PASTEL_LIGHT },
  ocean: { dark: OCEAN_DARK, ultra: OCEAN_ULTRA, light: OCEAN_LIGHT },
  emerald: { dark: EMERALD_DARK, ultra: EMERALD_ULTRA, light: EMERALD_LIGHT },
};
