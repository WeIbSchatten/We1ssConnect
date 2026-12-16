// Desktop build: the part of the Android module the shared screens use, served by the Tauri app
// (rust/desktop). Servers, configs and tokens stay in Rust; see src/lib/*.web.ts for the rest.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { InstalledApp, VpnStatus } from './index';

export type { AppMode, InstalledApp, VpnState, VpnStatus } from './index';

/** What rust/desktop/src/window.rs puts into the page before any script runs. */
export interface Snapshot {
  state: unknown;
  status: VpnStatus;
  geoUpdatedAt: number;
  /** The end of this build's file name in a release, such as windows-amd64-setup.exe. */
  platform: string;
  version: string;
}

/** The order of IP_SERVICES in rust/desktop/src/app.rs; nothing else is fetched through the tunnel. */
const IP_SERVICES = ['https://api.ip.sb/geoip', 'https://ipwho.is/'];

type Events = { onStatus: VpnStatus; onDownload: { done: number; total: number } };
type Listener<T> = (payload: T) => void;

const injected = (window as unknown as { __WE1SS__?: Snapshot }).__WE1SS__;
let status: VpnStatus = injected?.status ?? { state: 'disconnected', error: null };
let geoAt = injected?.geoUpdatedAt ?? 0;

const listeners: { [K in keyof Events]: Set<Listener<Events[K]>> } = { onStatus: new Set(), onDownload: new Set() };

function setStatus(next: VpnStatus) {
  status = next;
  listeners.onStatus.forEach((l) => l(next));
}

void listen<VpnStatus>('status', (e) => setStatus(e.payload));
void listen<Events['onDownload']>('download', (e) => listeners.onDownload.forEach((l) => l(e.payload)));
// A reloaded page still carries the first snapshot.
void invoke<Snapshot>('snapshot').then((now) => {
  geoAt = now.geoUpdatedAt;
  if (now.status.state !== status.state) setStatus(now.status);
}, () => undefined);

/** Subscribes before the listener is confirmed, and drops it even when dropped that early. */
function on<T>(event: string, cb: (payload: T) => void): () => void {
  const stop = listen<T>(event, (e) => cb(e.payload));
  return () => void stop.then((off) => off());
}

const XrayVpn = {
  status: () => status,
  xrayVersion: () => invoke<string>('xray_version'),
  setKillSwitch: (on: boolean) => void invoke('set_kill_switch', { on }),
  vpnModeAvailable: () => invoke<{ ok: boolean; reason: string }>('vpn_mode_available'),
  onWarning: (cb: (key: string) => void) => on('warning', cb),
  observation: async () => JSON.stringify(await invoke('observation')),
  balancerTarget: () => invoke<string>('balancer_target'),
  traffic: async () => JSON.stringify(await invoke('traffic')),
  httpGet: async (url: string) => JSON.stringify(await invoke('exit_ip', { service: IP_SERVICES.indexOf(url) })),
  openUrl: (url: string) => invoke<void>('open_url', { url }),
  geoUpdatedAt: () => geoAt,
  setGeoUpdatedAt: (at: number) => void (geoAt = at),
  installedApps: async (): Promise<InstalledApp[]> => [],
  appIcon: async () => null,
  // Android draws its notification and tile in this language; here the tray reads the settings.
  setItem: () => undefined,
  addListener: <K extends keyof Events>(event: K, listener: Listener<Events[K]>) => {
    listeners[event].add(listener);
    return { remove: () => listeners[event].delete(listener) };
  },
};

export default XrayVpn;
export const version = injected?.version ?? '0.0.0';
export const savedState = injected?.state;
