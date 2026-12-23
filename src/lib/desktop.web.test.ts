import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import { loginToPortal, verifyLogin } from './account';
import { portalErrorText, refreshErrorText, vpnErrorText } from './errors';
import './live';
import { toError } from './native';
import { getState, hasServers, saved, selectServer, updateSettings } from './store';
import { refreshAll } from './subscription';
import { DEFAULT_SETTINGS } from './types';
import { applySelection, connect } from './vpn';

const initial = { profiles: [], selectedId: null, settings: DEFAULT_SETTINGS };

jest.mock('@tauri-apps/api/event', () => ({ listen: jest.fn(async () => () => undefined) }));
jest.mock('@tauri-apps/api/core', () => ({ invoke: jest.fn(() => new Promise(() => undefined)) }));

const native = invoke as unknown as jest.Mock;
const subscribed = (listen as unknown as jest.Mock).mock.calls as [string, (e: { payload: unknown }) => void][];
const tell = (event: string, payload: unknown) => subscribed.filter(([name]) => name === event).forEach(([, cb]) => cb({ payload }));
let answers: Record<string, () => unknown>;

beforeEach(() => {
  answers = { snapshot: () => ({ state: initial, status: { state: 'disconnected', error: null }, geoUpdatedAt: 0 }) };
  native.mockReset();
  // Every command goes through one Tauri command, "call".
  native.mockImplementation(async (_: string, { command }: Call) => answers[command]?.());
});

interface Call {
  command: string;
  args: Record<string, unknown>;
}

const sent = (): Call[] => native.mock.calls.map(([, call]) => call);
const calls = () => sent().map(({ command }) => command);

test('a connection waits until Rust has the settings it depends on', async () => {
  let finish!: () => void;
  answers.update_settings = () => new Promise<void>((resolve) => (finish = resolve));
  answers.connect = () => true;
  updateSettings({ desktopMode: 'vpn' });
  expect(getState().settings.desktopMode).toBe('vpn');
  const connecting = connect();
  await Promise.resolve();
  await Promise.resolve();
  expect(calls()).toEqual(['update_settings']);
  finish();
  await connecting;
  expect(calls()).toEqual(['update_settings', 'connect']);
});

test('a refused change goes back to what Rust has', async () => {
  answers.update_settings = () => Promise.reject({ code: 'other', message: 'no' });
  updateSettings({ mux: true });
  expect(getState().settings.mux).toBe(true);
  await saved();
  expect(getState().settings.mux).toBe(false);
});

test('the chosen server is saved before it is applied to the tunnel', async () => {
  selectServer('auto');
  await applySelection();
  expect(sent().slice(0, 2)).toEqual([
    { command: 'select_server', args: { id: 'auto' } },
    { command: 'apply_selection', args: {} },
  ]);
});

test('a server chosen in the tray menu shows its own address, and only while connected', async () => {
  tell('server', 'fi');
  expect(calls()).not.toContain('exit_ip');
  jest.useFakeTimers();
  tell('status', { state: 'connected', error: null });
  native.mockClear();
  tell('server', 'fi');
  expect(calls()).toContain('exit_ip');
  tell('status', { state: 'disconnected', error: null });
  jest.useRealTimers();
});

test('a company profile without a listed server can still connect', () => {
  const profile = { id: 'c', name: 'c', updatedAt: 0, servers: [], restricted: true };
  expect(hasServers({ ...initial, profiles: [{ ...profile, connectable: true }] })).toBe(true);
  expect(hasServers({ ...initial, profiles: [{ ...profile, connectable: false }] })).toBe(false);
});

test('Rust errors read like the rest of the app', () => {
  const text = (code: string, extra = {}) => portalErrorText(toError({ code, message: 'raw', ...extra }), 'https://vpn.example');
  expect(text('network')).toBe('raw');
  expect(text('too_many_attempts', { retryAfter: 30 })).toBe('Слишком много попыток. Повторите через 30 с.');
  expect(text('must_change_password')).toContain('https://vpn.example/portal');
  expect(text('app_update_required')).toBe('Серверу нужна более новая версия We1ssConnect. Обновите приложение.');
  expect(refreshErrorText(toError({ code: 'unauthorized', message: '' }))).toBe('Требуется вход');
  expect(toError({ code: 'vpn-declined', message: '' }).message).toBe('Установщику нужны права администратора. Ничего не изменилось.');
  expect(vpnErrorText('config-rejected')).toMatch(/^Xray не принимает настройки/);
  expect(vpnErrorText('core-stopped')).toBe('Ядро Xray остановилось. Подключитесь снова.');
});

test('a partly failed refresh names the subscriptions that failed', async () => {
  answers.refresh_all = () => [
    { name: 'Work', error: { code: 'unauthorized', message: '' } },
    { name: 'Home', error: { code: 'other', message: 'HTTP 502' } },
  ];
  await expect(refreshAll()).rejects.toThrow('Work: Требуется вход\nHome: HTTP 502');
});

const held = {
  base: 'https://vpn.example',
  login: 'a.smirnova',
  challenge: 'ch-1',
  method: 'email' as const,
  emailHint: 'i•••@corp.example',
  error: 'two_factor_required',
};

test('a login with a second factor is held, then ends with the saved profile', async () => {
  const profile = { id: 'p1', name: 'Work', updatedAt: 0, servers: [] };
  answers.login = () => ({ held });
  await expect(loginToPortal('vpn.example', 'a.smirnova', 'pw')).resolves.toEqual({ held });
  expect(sent().at(-1)).toEqual({
    command: 'login',
    args: { address: 'vpn.example', login: 'a.smirnova', password: 'pw', language: 'ru' },
  });

  answers.verify_login = () => 'p1';
  answers.snapshot = () => ({ state: { ...initial, profiles: [profile] } });
  await expect(verifyLogin(held, '123456')).resolves.toEqual(profile);
  expect(sent()).toContainEqual({ command: 'verify_login', args: { held, code: '123456' } });
});

test('refusals of the second step have their own texts', async () => {
  answers.verify_login = () => Promise.reject({ code: 'wrong_code', message: 'wrong_code' });
  const err = await verifyLogin(held, '0').catch((e: unknown) => e);
  expect(portalErrorText(err, held.base)).toBe('Неверный код');
  const text = (code: string) => portalErrorText(toError({ code, message: code }), held.base);
  expect(text('login_expired')).toBe('Эта попытка входа завершена. Введите пароль ещё раз.');
  expect(text('email_unavailable')).toMatch(/^Не удалось отправить код/);
});
