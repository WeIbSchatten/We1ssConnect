// The shared adapters on Android, against a module that answers like XrayVpnModule.kt.
import { requireNativeModule } from 'expo';

import { t } from './i18n';
import { PortalError } from './portal';
import { getState } from './store';
import { refreshProfile } from './subscription';
import { getVpnStatus } from './vpn';

type Listener = (e: { name: string; data: string }) => void;

jest.mock('expo', () => {
  const snapshot = {
    state: {
      profiles: [{ id: 'p1', name: 'Work', updatedAt: 0, servers: [] }],
      selectedId: null,
      settings: { language: 'en' },
    },
    status: { state: 'connected', error: null },
    geoUpdatedAt: 5,
  };
  const answer = JSON.stringify({ ok: snapshot });
  const listeners = new Set<Listener>();
  const native = {
    snapshot: () => answer,
    call: jest.fn(async () => answer),
    addListener: (_: string, listener: Listener) => {
      listeners.add(listener);
      return { remove: () => listeners.delete(listener) };
    },
    emit: (name: string, data: unknown) => listeners.forEach((l) => l({ name, data: JSON.stringify(data) })),
  };
  return { requireNativeModule: () => native };
});

const native = requireNativeModule<{ call: jest.Mock; emit(name: string, data: unknown): void }>('XrayVpn');

test('an opened app shows the saved profiles and a tunnel that already runs', () => {
  expect(getState().profiles.map((p) => p.name)).toEqual(['Work']);
  expect(getVpnStatus()).toEqual({ state: 'connected', error: null });
  expect(t('cancel')).toBe('Cancel');

  native.emit('status', { state: 'blocked', error: 'server unreachable' });
  expect(getVpnStatus().state).toBe('blocked');
  native.emit('state', { ...getState(), profiles: [] });
  expect(getState().profiles).toEqual([]);
});

test('a command gets its arguments as JSON and its refusal as a code', async () => {
  const error = { code: 'too_many_attempts', message: 'x', retryAfter: 30 };
  native.call.mockResolvedValueOnce(JSON.stringify({ error }));
  const err = await refreshProfile('p1').catch((e: unknown) => e);
  expect(native.call).toHaveBeenLastCalledWith('refresh_profile', '{"id":"p1"}');
  expect(err).toBeInstanceOf(PortalError);
  expect(err).toMatchObject({ code: 'too_many_attempts', retryAfter: 30 });
});
