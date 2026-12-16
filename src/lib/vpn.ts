// the config is built and Xray started in Rust (rust/engine).
import { useSyncExternalStore } from 'react';
import { PermissionsAndroid, Platform } from 'react-native';
import XrayVpn, { type VpnStatus } from 'xray-vpn';

import { t } from './i18n';
import { call } from './native';
import { getState, hasServers, saved } from './store';
import type { Server } from './types';

export { vpnErrorText } from './errors';

let status: VpnStatus = XrayVpn.status();
const statusListeners = new Set<() => void>();

XrayVpn.addListener('onStatus', (next) => {
  status = next;
  statusListeners.forEach((l) => l());
});

export function getVpnStatus(): VpnStatus {
  return status;
}

export function subscribeVpnStatus(onChange: () => void) {
  statusListeners.add(onChange);
  status = XrayVpn.status();
  return () => {
    statusListeners.delete(onChange);
  };
}

export function useVpnStatus(): VpnStatus {
  return useSyncExternalStore(subscribeVpnStatus, () => status);
}

export function isActive(): boolean {
  return status.state === 'connected' || status.state === 'connecting' || status.state === 'blocked';
}

/** Resolves with a warning to show when the tunnel went up without part of the routing rules. */
export async function connect(): Promise<string | undefined> {
  await saved();
  const geo = await call<boolean>('connect');
  // Android 13+: without it the "connected" notification, and the app in the system's list of
  // running apps, stay hidden. The VPN works either way, so a refusal is not an error.
  if (Platform.OS === 'android' && Number(Platform.Version) >= 33) {
    void PermissionsAndroid.request('android.permission.POST_NOTIFICATIONS').catch(() => undefined);
  }
  return geo ? undefined : t('geoUnavailable');
}

export function disconnect(): void {
  void call('disconnect');
}

/** Applies the current selection to the running tunnel without reconnecting. */
export async function applySelection(): Promise<void> {
  await saved();
  await call('apply_selection');
}

/** Settings that are part of the config need a reconnect to take effect. */
export async function reconnectIfActive(): Promise<string | undefined> {
  return isActive() ? connect() : undefined;
}

/** Round trip to the visible servers' own addresses; works with the VPN on. */
export function serverPings(_servers: Server[]): Promise<Record<string, number>> {
  return call<Record<string, number>>('server_pings');
}

let lastPingAll = 0;
let pinging: Promise<void> | null = null;

/** Measures every server's delay: to the server itself, or through it with the VPN off. */
export function pingAll(): Promise<void> {
  pinging ??= saved()
    .then(() => call('ping_all'))
    .then(() => void (lastPingAll = Date.now()))
    .finally(() => (pinging = null));
  return pinging;
}

/** Pings once in a while on its own when the VPN is off and the setting allows it. */
export function autoPing(): void {
  const { autoPing: on, pingMode } = getState().settings;
  if (!on || (pingMode === 'full' && isActive())) return;
  if (Date.now() - lastPingAll < 3 * 60_000 || !hasServers()) return;
  pingAll().catch(() => undefined);
}
