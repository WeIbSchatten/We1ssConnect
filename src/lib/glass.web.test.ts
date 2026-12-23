import { onGlass, pageColor } from './glass';
import { PALETTES } from './palettes';

jest.mock('@tauri-apps/api/event', () => ({ listen: jest.fn(async () => () => undefined) }));
jest.mock('@tauri-apps/api/core', () => ({ invoke: jest.fn(() => new Promise(() => undefined)) }));

test('on glass one tint lies under the page, and dialogs stay solid', () => {
  const dark = { ...PALETTES.ocean.dark, bg: '#0a0d14', surface: '#121722' };
  const p = onGlass(dark);
  expect(p.bg).toBe('transparent');
  expect(p.surface).toBe('rgba(18, 23, 34, 0.55)');
  expect(p.elevated).toBe(dark.elevated);
  expect(pageColor(p)).toBe('rgba(10, 13, 20, 0.5)');
});

test('without glass the page is painted solid', () => {
  expect(pageColor(PALETTES.ocean.ultra)).toBe('#000000');
});
