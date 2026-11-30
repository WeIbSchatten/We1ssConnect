jest.mock('xray-vpn', () => ({
  __esModule: true,
  default: {
    // Settings saved by 1.11.x, before the kill switch and the desktop mode existed.
    getItem: () => JSON.stringify({ profiles: [], selectedId: null, settings: { ruDirect: true } }),
    setItem: () => undefined,
  },
}));

import { getState } from './store';

test('loads settings saved before the kill switch as off and the desktop mode as proxy', () => {
  const { settings } = getState();
  expect(settings.ruDirect).toBe(true);
  expect(settings.killSwitch).toBe(false);
  expect(settings.desktopMode).toBe('proxy');
});
