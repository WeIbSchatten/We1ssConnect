import { requireNativeModule, type EventSubscription } from 'expo';

/** blocked: the kill switch holds the tunnel while the server cannot be reached. */
export type VpnState = 'disconnected' | 'connecting' | 'connected' | 'blocked' | 'error';

export interface VpnStatus {
  state: VpnState;
  error: string | null;
}

export type AppMode = 'all' | 'include' | 'exclude';

export interface InstalledApp {
  id: string;
  name: string;
  system: boolean;
}

interface XrayVpnNative {
  status(): VpnStatus;
  xrayVersion(): Promise<string>;
  convertShareLinks(text: string): Promise<string>;
  /** Delays while the VPN is off (libXray starts its own short-lived instance). */
  ping(configs: string[], url: string, timeoutSeconds: number): Promise<number[]>;
  prepare(): Promise<boolean>;
  /** desktopMode is ignored on Android. */
  start(
    config: string,
    title: string,
    target: string,
    appMode: AppMode,
    apps: string[],
    killSwitch: boolean,
    desktopMode: 'proxy' | 'vpn',
  ): void;
  /** Applies to the running tunnel; turning it off while blocked takes the tunnel down. */
  setKillSwitch(on: boolean): void;
  /** Android: opens the system VPN settings (always-on, block connections without VPN). */
  openVpnSettings?(): void;
  /** Desktop only: whether VPN mode can run here; reason is an error code when not. */
  vpnModeAvailable?(): Promise<{ ok: boolean; reason: string }>;
  /** Desktop only: a one-off warning (an i18n key); returns the unsubscribe function. */
  onWarning?(cb: (key: string) => void): () => void;
  stop(): void;
  /** Running instance only: JSON [{tag, alive, delay, error}]. */
  observation(): Promise<string>;
  /** Running instance only: the server outbound the balancer uses now. */
  balancerTarget(): Promise<string>;
  /** Running instance only: pins a server outbound; "" goes back to automatic. */
  setTarget(target: string): Promise<void>;
  /** Running instance only: JSON {up, down} in bytes. */
  traffic(): Promise<string>;
  /** Running instance only: GET through the tunnel. */
  httpGet(url: string, timeoutMs: number): Promise<string>;
  delay(url: string, outboundTag: string, timeoutMs: number): Promise<number>;
  /** JSON [{host, port, udp}] → delay to each server's address in ms, -1 when unreachable. */
  serverPing(targetsJson: string, timeoutMs: number): Promise<number[]>;
  /** Xray JSON with outbounds → share links, one per line. */
  shareLinks(xrayJson: string): Promise<string>;
  /** Downloads file name → URL into the rule file folder; resolves with geoUpdatedAt(). */
  downloadGeo(files: Record<string, string>): Promise<number>;
  /** When geoip.dat and geosite.dat were saved (ms), or 0 when either is missing. */
  geoUpdatedAt(): number;
  installedApps(): Promise<InstalledApp[]>;
  appIcon(packageName: string): Promise<string | null>;
  getItem(key: string): string | null;
  setItem(key: string, value: string | null): void;
  /** Desktop only: an HTTP request from outside the webview, which CORS would block. */
  request?(
    method: string,
    url: string,
    userAgent: string,
    headers: Record<string, string>,
    body: string,
  ): Promise<{ status: number; body: string; headers: Record<string, string> }>;
  /** Desktop only: opens a link (https, tg://) in the system's default app. */
  openUrl?(url: string): Promise<void>;
  /** Desktop only: the computer's name; the webview's own device name is the browser's. */
  deviceName?(): string;
  /** The device's preferred ABI, such as arm64-v8a. */
  abi(): string;
  /** Desktop only: "Connect / disconnect" in the tray menu; returns the unsubscribe function. */
  onTrayToggle?(cb: () => void): () => void;
  /** Android: whether battery optimization leaves the VPN alone (otherwise the system may stop it). */
  backgroundAllowed?(): boolean;
  /** Android: opens the system prompt that exempts the app from battery optimization. */
  allowBackground?(): void;
  /** Downloads the APK and opens the system installer; progress arrives as onDownload. */
  installUpdate(url: string): Promise<void>;
  addListener(event: 'onStatus', listener: (status: VpnStatus) => void): EventSubscription;
  addListener(event: 'onDownload', listener: (p: { done: number; total: number }) => void): EventSubscription;
}

const XrayVpn = requireNativeModule<XrayVpnNative>('XrayVpn');

export default XrayVpn;
