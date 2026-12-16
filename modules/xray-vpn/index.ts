// The connection as the shared screens use it. The logic is in Rust (rust/app-core/src/app.rs);
// servers, configs and tokens stay there.
import { initial, invoke, listen, system } from './bridge';
import type { Snapshot, VpnStatus } from './types';

export { initial, invoke, listen } from './bridge';
export type { AppMode, InstalledApp, Snapshot, VpnState, VpnStatus } from './types';

/** The order of IP_SERVICES in rust/app-core/src/app.rs; nothing else is fetched through the tunnel. */
const IP_SERVICES = ['https://api.ip.sb/geoip', 'https://ipwho.is/'];

type Events = { onStatus: VpnStatus; onDownload: { done: number; total: number } };
type Listener<T> = (payload: T) => void;

let status: VpnStatus = initial?.status ?? { state: 'disconnected', error: null };
let geoAt = initial?.geoUpdatedAt ?? 0;

const listeners: { [K in keyof Events]: Set<Listener<Events[K]>> } = { onStatus: new Set(), onDownload: new Set() };

function setStatus(next: VpnStatus) {
  status = next;
  listeners.onStatus.forEach((l) => l(next));
}

listen<VpnStatus>('status', setStatus);
listen<Events['onDownload']>('download', (p) => listeners.onDownload.forEach((l) => l(p)));
// A reloaded page still carries the first snapshot.
void invoke<Snapshot>('snapshot').then((now) => {
  geoAt = now.geoUpdatedAt;
  if (now.status.state !== status.state) setStatus(now.status);
}, () => undefined);

const XrayVpn = {
  ...system,
  status: () => status,
  xrayVersion: () => invoke<string>('xray_version'),
  setKillSwitch: (on: boolean) => void invoke('set_kill_switch', { on }),
  /** Desktop: a one-off warning (an i18n key); returns the unsubscribe function. */
  onWarning: (cb: (key: string) => void) => listen('warning', cb),
  observation: () => invoke<{ tag: string; alive: boolean; delay: number }[]>('observation'),
  balancerTarget: () => invoke<string>('balancer_target'),
  traffic: () => invoke<{ up: number; down: number }>('traffic'),
  /** What an address service says about the tunnel's exit. */
  exitIp: (url: string) => invoke<Record<string, unknown>>('exit_ip', { service: IP_SERVICES.indexOf(url) }),
  geoUpdatedAt: () => geoAt,
  setGeoUpdatedAt: (at: number) => void (geoAt = at),
  addListener: <K extends keyof Events>(event: K, listener: Listener<Events[K]>) => {
    listeners[event].add(listener);
    return { remove: () => listeners[event].delete(listener) };
  },
};

export default XrayVpn;
export const version = initial?.version ?? '0.0.0';
