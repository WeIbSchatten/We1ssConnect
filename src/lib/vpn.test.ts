import XrayVpn from 'xray-vpn';

jest.mock('xray-vpn', () => {
  const statusListeners: ((s: unknown) => void)[] = [];
  const saved = {
    profiles: [
      {
        id: 'p',
        name: 'p',
        updatedAt: 0,
        servers: [{ id: 's', name: 'Server', outbound: { protocol: 'vless', settings: { address: '203.0.113.1', port: 443 } } }],
      },
    ],
    selectedId: 's',
    settings: { killSwitch: true, desktopMode: 'vpn' },
  };
  return {
    __esModule: true,
    default: {
      status: () => ({ state: 'disconnected', error: null }),
      addListener: (_: string, l: (s: unknown) => void) => statusListeners.push(l),
      emit: (s: unknown) => statusListeners.forEach((l) => l(s)),
      prepare: async () => true,
      start: jest.fn(),
      geoUpdatedAt: () => Date.now(),
      downloadGeo: async () => Date.now(),
      getItem: (k: string) => (k === 'state.v1' ? JSON.stringify(saved) : null),
      setItem: () => undefined,
    },
  };
});

import { connect, isActive } from './vpn';

const native = XrayVpn as unknown as { start: jest.Mock; emit(s: unknown): void };

test('connect hands the kill switch and the desktop mode to the native side', async () => {
  await connect();
  const args = native.start.mock.calls[0];
  expect(args[5]).toBe(true);
  expect(args[6]).toBe('vpn');
});

test('a blocked tunnel still counts as active', () => {
  native.emit({ state: 'blocked', error: null });
  expect(isActive()).toBe(true);
});
