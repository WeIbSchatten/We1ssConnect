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

/** What the screens draw first. */
export interface Snapshot {
  state: unknown;
  status: VpnStatus;
  geoUpdatedAt: number;
  /** The end of this build's file name in a release, such as windows-amd64-setup.exe. */
  platform: string;
  version: string;
  /** Desktop: the window lies on Liquid Glass, which shows where the page is transparent. */
  glass?: boolean;
}

/** What only one of the systems has, besides the commands in Rust. */
export interface SystemParts {
  /** Whether the app can download and install its own updates. */
  updates: boolean;
  /** Android draws its notification and tile in this language. */
  setLanguage?(language: string): void;
  /** Android: the apps that can be routed one by one. */
  installedApps?(): Promise<InstalledApp[]>;
  appIcon?(packageName: string): Promise<string | null>;
  /** Android: whether battery optimization leaves the VPN alone (otherwise the system may stop it). */
  backgroundAllowed?(): boolean;
  /** Android: opens the system prompt that exempts the app from battery optimization. */
  allowBackground?(): void;
  /** Android: opens the system VPN settings (always-on, block connections without VPN). */
  openVpnSettings?(): void;
  /** Phones: hands the app's log to another app. */
  shareLog?(): void;
  /** Desktop: whether VPN mode can run here; reason is an error code when not. */
  vpnModeAvailable?(): Promise<{ ok: boolean; reason: string }>;
  /** Desktop: the server was changed from the tray menu, and the tunnel has moved to it. */
  onServerChosen?(cb: () => void): () => void;
  /** Desktop: opens a link (https, tg://) in the system's default app. */
  openUrl?(url: string): Promise<void>;
}
