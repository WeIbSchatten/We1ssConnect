// The colour presets of the We1ssBoard panel, a little brighter for a small screen.
/** Energy comes in series, after the editions of Red Bull cans. */
export type EnergyEdition = 'classic' | 'sugarfree' | 'winter' | 'coconut' | 'tropical' | 'red';
export type StylePreset = 'ocean' | 'emerald' | 'pastel' | 'mono' | 'obsidian' | EnergyEdition;

export const PLAIN_PRESETS: StylePreset[] = ['ocean', 'emerald', 'pastel', 'mono', 'obsidian'];
export const ENERGY_EDITIONS: EnergyEdition[] = ['classic', 'sugarfree', 'winter', 'coconut', 'tropical', 'red'];

/** Three colours that tell a preset from the others at a glance; Energy's are those of its cans. */
export const SWATCHES: Record<StylePreset, [string, string, string]> = {
  ocean: ['#14264f', '#2f74ff', '#9cc3ff'],
  emerald: ['#0f3326', '#34d399', '#b5f0d8'],
  pastel: ['#a8a3f6', '#f6d5ee', '#f8ffa1'],
  mono: ['#111111', '#8f8f8f', '#f5f5f5'],
  obsidian: ['#050506', '#34343a', '#a9c7ff'],
  classic: ['#1c2f6e', '#c7ccd6', '#db0a40'],
  sugarfree: ['#0b5d8f', '#9fd2ef', '#e9eef3'],
  winter: ['#1b2f4a', '#9fd4ff', '#e6f2fb'],
  coconut: ['#f7f2e8', '#a07850', '#15a3b8'],
  tropical: ['#1a1606', '#ffc906', '#ff8a00'],
  red: ['#1a0a0e', '#e8364f', '#3fae6a'],
};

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

// Obsidian: black glass and chrome. The panel's accent is white; a cold blue tells it from Mono.
const OBSIDIAN_DARK: Palette = {
  bg: '#050506',
  surface: '#0f0f10',
  surface2: '#18181a',
  elevated: '#141416',
  border: 'rgba(255, 255, 255, 0.08)',
  borderStrong: 'rgba(255, 255, 255, 0.17)',
  text: '#f2f2f2',
  text2: '#b5b5b5',
  text3: '#8c8c8c',
  accent: '#a9c7ff',
  accentHover: '#c3d8ff',
  accentActive: '#8fb4f7',
  onAccent: '#0a1426',
  accentSoft: 'rgba(169, 199, 255, 0.14)',
  success: '#8fe3b0',
  warning: '#e9c46a',
  error: '#ff8f8f',
  info: '#a9c7ff',
  chart: ['#a9c7ff', '#ececec', '#e9c46a'],
};

const OBSIDIAN_ULTRA: Palette = {
  ...OBSIDIAN_DARK,
  bg: '#000000',
  surface: '#0a0a0a',
  surface2: '#111112',
  elevated: '#0e0e0f',
};

const OBSIDIAN_LIGHT: Palette = {
  bg: '#e9e9e9',
  surface: '#f7f7f7',
  surface2: '#f0f0f0',
  elevated: '#ffffff',
  border: 'rgba(0, 0, 0, 0.08)',
  borderStrong: 'rgba(0, 0, 0, 0.17)',
  text: '#0d0d0d',
  text2: '#424242',
  text3: '#626262',
  accent: '#33608f',
  accentHover: '#3f72a8',
  accentActive: '#284d74',
  onAccent: '#ffffff',
  accentSoft: 'rgba(51, 96, 143, 0.1)',
  success: '#1f7a45',
  warning: '#8a5a10',
  error: '#b3362f',
  info: '#33608f',
  chart: ['#33608f', '#8c8c8c', '#8a5a10'],
};

// Classic: blue and silver, red and yellow.
const CLASSIC_DARK: Palette = {
  bg: '#0b1330',
  surface: '#121e48',
  surface2: '#192858',
  elevated: '#16224f',
  border: 'rgba(200, 210, 235, 0.12)',
  borderStrong: 'rgba(200, 210, 235, 0.24)',
  text: '#eef1f8',
  text2: '#b8c0d8',
  text3: '#8d97b6',
  accent: '#ff4a75',
  accentHover: '#ff6b8f',
  accentActive: '#e8305f',
  onAccent: '#24030d',
  accentSoft: 'rgba(255, 74, 117, 0.17)',
  success: '#4fd18b',
  warning: '#ffc906',
  error: '#ff6b81',
  info: '#7aa2ff',
  chart: ['#e0174a', '#ffc906', '#7aa2ff'],
};

const CLASSIC_ULTRA: Palette = {
  ...CLASSIC_DARK,
  bg: '#000000',
  surface: '#080e20',
  surface2: '#0d142c',
  elevated: '#0a0f24',
};

const CLASSIC_LIGHT: Palette = {
  bg: '#e6e9f0',
  surface: '#ffffff',
  surface2: '#eef1f6',
  elevated: '#ffffff',
  border: 'rgba(20, 35, 90, 0.10)',
  borderStrong: 'rgba(20, 35, 90, 0.20)',
  text: '#0f1d4a',
  text2: '#38446e',
  text3: '#56618a',
  accent: '#c8093a',
  accentHover: '#de1a4b',
  accentActive: '#a80731',
  onAccent: '#ffffff',
  accentSoft: 'rgba(200, 9, 58, 0.08)',
  success: '#1f7a45',
  warning: '#8a6200',
  error: '#b3243a',
  info: '#1c2f9e',
  chart: ['#c8093a', '#1c2f9e', '#8a6200'],
};

// Sugarfree: light blue and silver.
const SUGARFREE_DARK: Palette = {
  bg: '#08161f',
  surface: '#0f2331',
  surface2: '#152d3f',
  elevated: '#122838',
  border: 'rgba(160, 215, 240, 0.12)',
  borderStrong: 'rgba(160, 215, 240, 0.24)',
  text: '#eaf5fb',
  text2: '#b0cbdb',
  text3: '#86a3b5',
  accent: '#4fb6ec',
  accentHover: '#6cc4f1',
  accentActive: '#2fa2de',
  onAccent: '#05202f',
  accentSoft: 'rgba(79, 182, 236, 0.15)',
  success: '#5fd39b',
  warning: '#f2c25b',
  error: '#ff6b81',
  info: '#8fd0f5',
  chart: ['#4fb6ec', '#e0174a', '#f2c25b'],
};

const SUGARFREE_ULTRA: Palette = {
  ...SUGARFREE_DARK,
  bg: '#000000',
  surface: '#071016',
  surface2: '#0b1720',
  elevated: '#081219',
};

const SUGARFREE_LIGHT: Palette = {
  bg: '#eaf4fa',
  surface: '#ffffff',
  surface2: '#e8f2f8',
  elevated: '#ffffff',
  border: 'rgba(10, 70, 110, 0.10)',
  borderStrong: 'rgba(10, 70, 110, 0.20)',
  text: '#0b2a3d',
  text2: '#33536a',
  text3: '#4f6c80',
  accent: '#0b74ad',
  accentHover: '#1185c4',
  accentActive: '#08618f',
  onAccent: '#ffffff',
  accentSoft: 'rgba(11, 116, 173, 0.09)',
  success: '#1f7a45',
  warning: '#8a5a10',
  error: '#b3243a',
  info: '#0b74ad',
  chart: ['#0b74ad', '#c8093a', '#8a5a10'],
};

// Winter Edition: frost, ice and silver.
const WINTER_DARK: Palette = {
  bg: '#0b1220',
  surface: '#121d31',
  surface2: '#18263e',
  elevated: '#152238',
  border: 'rgba(190, 225, 255, 0.12)',
  borderStrong: 'rgba(190, 225, 255, 0.24)',
  text: '#eef6fd',
  text2: '#bcd0e2',
  text3: '#90a6bb',
  accent: '#9fd4ff',
  accentHover: '#b8e0ff',
  accentActive: '#84c6fa',
  onAccent: '#0b1a2e',
  accentSoft: 'rgba(159, 212, 255, 0.14)',
  success: '#7fe0c0',
  warning: '#f2d07a',
  error: '#ff8a9a',
  info: '#b9dcff',
  chart: ['#9fd4ff', '#ffffff', '#f2d07a'],
};

const WINTER_ULTRA: Palette = {
  ...WINTER_DARK,
  bg: '#000000',
  surface: '#080d16',
  surface2: '#0c131f',
  elevated: '#090f19',
};

const WINTER_LIGHT: Palette = {
  bg: '#eef5fb',
  surface: '#ffffff',
  surface2: '#ebf3fa',
  elevated: '#ffffff',
  border: 'rgba(30, 70, 120, 0.10)',
  borderStrong: 'rgba(30, 70, 120, 0.20)',
  text: '#13253d',
  text2: '#3b5170',
  text3: '#566c88',
  accent: '#2a6fb5',
  accentHover: '#3a80c7',
  accentActive: '#1f5c99',
  onAccent: '#ffffff',
  accentSoft: 'rgba(42, 111, 181, 0.09)',
  success: '#1f7a5e',
  warning: '#8a5a10',
  error: '#b0384a',
  info: '#2a6fb5',
  chart: ['#2a6fb5', '#7fb8e8', '#8a5a10'],
};

// Coconut Edition: white, coconut and azure.
const COCONUT_DARK: Palette = {
  bg: '#14110d',
  surface: '#1f1a14',
  surface2: '#28221a',
  elevated: '#241e17',
  border: 'rgba(245, 230, 205, 0.10)',
  borderStrong: 'rgba(245, 230, 205, 0.20)',
  text: '#f7f2e8',
  text2: '#d2c6b2',
  text3: '#a3967f',
  accent: '#3cc6d6',
  accentHover: '#5ad2df',
  accentActive: '#25b0c0',
  onAccent: '#052126',
  accentSoft: 'rgba(60, 198, 214, 0.14)',
  success: '#7fd6a0',
  warning: '#f0c36b',
  error: '#ff8a8a',
  info: '#7fd3e0',
  chart: ['#3cc6d6', '#e3c9a0', '#f0c36b'],
};

const COCONUT_ULTRA: Palette = {
  ...COCONUT_DARK,
  bg: '#000000',
  surface: '#0e0c09',
  surface2: '#14110d',
  elevated: '#100e0a',
};

const COCONUT_LIGHT: Palette = {
  bg: '#f6f2ea',
  surface: '#fffdf9',
  surface2: '#f1ebe0',
  elevated: '#ffffff',
  border: 'rgba(70, 50, 25, 0.10)',
  borderStrong: 'rgba(70, 50, 25, 0.20)',
  text: '#1d2a44',
  text2: '#44506b',
  text3: '#606a82',
  accent: '#0b7787',
  accentHover: '#0f8ea3',
  accentActive: '#085f6c',
  onAccent: '#ffffff',
  accentSoft: 'rgba(15, 142, 163, 0.09)',
  success: '#2f7a3a',
  warning: '#8a5a10',
  error: '#b3362f',
  info: '#0f7f93',
  chart: ['#0f8ea3', '#a07850', '#8a5a10'],
};

// Tropical Edition: sunny yellow and mango.
const TROPICAL_DARK: Palette = {
  bg: '#13110a',
  surface: '#1e1a0f',
  surface2: '#272213',
  elevated: '#231e11',
  border: 'rgba(255, 220, 120, 0.11)',
  borderStrong: 'rgba(255, 220, 120, 0.22)',
  text: '#fbf6e6',
  text2: '#d6cba9',
  text3: '#a99d7c',
  accent: '#ffc906',
  accentHover: '#ffd43a',
  accentActive: '#e6b400',
  onAccent: '#1a1404',
  accentSoft: 'rgba(255, 201, 6, 0.13)',
  success: '#6fd39a',
  warning: '#ffb347',
  error: '#ff7a7a',
  info: '#8fc9ff',
  chart: ['#ffc906', '#ff8a00', '#8fc9ff'],
};

const TROPICAL_ULTRA: Palette = {
  ...TROPICAL_DARK,
  bg: '#000000',
  surface: '#0e0c07',
  surface2: '#14110a',
  elevated: '#100e08',
};

const TROPICAL_LIGHT: Palette = {
  bg: '#fff9e6',
  surface: '#ffffff',
  surface2: '#fdf3d4',
  elevated: '#ffffff',
  border: 'rgba(90, 70, 0, 0.11)',
  borderStrong: 'rgba(90, 70, 0, 0.22)',
  text: '#231c05',
  text2: '#4f4420',
  text3: '#6b5f38',
  accent: '#8a6a00',
  accentHover: '#9e7a00',
  accentActive: '#735800',
  onAccent: '#ffffff',
  accentSoft: 'rgba(138, 106, 0, 0.10)',
  success: '#2f7a3a',
  warning: '#8a5a10',
  error: '#b3362f',
  info: '#33608f',
  chart: ['#8a6a00', '#c25e00', '#33608f'],
};

// Red Edition: watermelon red and green.
const RED_DARK: Palette = {
  bg: '#170a0d',
  surface: '#241115',
  surface2: '#2f161c',
  elevated: '#2a1419',
  border: 'rgba(255, 190, 200, 0.11)',
  borderStrong: 'rgba(255, 190, 200, 0.22)',
  text: '#fdf0f2',
  text2: '#dcb9bf',
  text3: '#ad8b92',
  accent: '#ff4d64',
  accentHover: '#ff6a7e',
  accentActive: '#e8394f',
  onAccent: '#2b0508',
  accentSoft: 'rgba(255, 77, 100, 0.15)',
  success: '#5fd08a',
  warning: '#f2c25b',
  error: '#ff8a8a',
  info: '#8fc0ff',
  chart: ['#ff4d64', '#5fd08a', '#f2c25b'],
};

const RED_ULTRA: Palette = {
  ...RED_DARK,
  bg: '#000000',
  surface: '#100809',
  surface2: '#180b0e',
  elevated: '#13090b',
};

const RED_LIGHT: Palette = {
  bg: '#fff3f4',
  surface: '#ffffff',
  surface2: '#fdeaed',
  elevated: '#ffffff',
  border: 'rgba(120, 20, 40, 0.10)',
  borderStrong: 'rgba(120, 20, 40, 0.20)',
  text: '#2b0d14',
  text2: '#5b2f38',
  text3: '#7a4f58',
  accent: '#c81d3a',
  accentHover: '#dc2f4c',
  accentActive: '#a8162f',
  onAccent: '#ffffff',
  accentSoft: 'rgba(200, 29, 58, 0.08)',
  success: '#1f7a45',
  warning: '#8a5a10',
  error: '#b3243a',
  info: '#33608f',
  chart: ['#c81d3a', '#2f8a55', '#8a5a10'],
};

export const PALETTES: Record<StylePreset, { dark: Palette; ultra: Palette; light: Palette }> = {
  mono: { dark: DARK, ultra: ULTRA, light: LIGHT },
  pastel: { dark: PASTEL_DARK, ultra: PASTEL_ULTRA, light: PASTEL_LIGHT },
  ocean: { dark: OCEAN_DARK, ultra: OCEAN_ULTRA, light: OCEAN_LIGHT },
  emerald: { dark: EMERALD_DARK, ultra: EMERALD_ULTRA, light: EMERALD_LIGHT },
  obsidian: { dark: OBSIDIAN_DARK, ultra: OBSIDIAN_ULTRA, light: OBSIDIAN_LIGHT },
  classic: { dark: CLASSIC_DARK, ultra: CLASSIC_ULTRA, light: CLASSIC_LIGHT },
  sugarfree: { dark: SUGARFREE_DARK, ultra: SUGARFREE_ULTRA, light: SUGARFREE_LIGHT },
  winter: { dark: WINTER_DARK, ultra: WINTER_ULTRA, light: WINTER_LIGHT },
  coconut: { dark: COCONUT_DARK, ultra: COCONUT_ULTRA, light: COCONUT_LIGHT },
  tropical: { dark: TROPICAL_DARK, ultra: TROPICAL_ULTRA, light: TROPICAL_LIGHT },
  red: { dark: RED_DARK, ultra: RED_ULTRA, light: RED_LIGHT },
};
