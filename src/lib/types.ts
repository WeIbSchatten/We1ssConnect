import type { AppMode } from 'xray-vpn';

import type { StylePreset } from './palettes';
import { EMPTY_RULES, type CustomRules } from './rules';

export interface XrayOutbound {
  protocol: string;
  tag?: string;
  settings?: Record<string, unknown>;
  streamSettings?: {
    security?: string;
    realitySettings?: { fingerprint?: string; [key: string]: unknown };
    tlsSettings?: { fingerprint?: string; [key: string]: unknown };
    [key: string]: unknown;
  };
  [key: string]: unknown;
}

export interface Server {
  id: string;
  name: string;
  outbound: XrayOutbound;
  /** Last measured delay in ms; -1 when the server did not answer. */
  ping?: number;
}

export interface UserInfo {
  upload: number;
  download: number;
  total: number;
  /** Unix seconds; 0 when the subscription never expires. */
  expire: number;
}

export interface Profile {
  id: string;
  name: string;
  /** Subscription URL; absent for servers added from share links. */
  url?: string;
  updatedAt: number;
  userInfo?: UserInfo;
  servers: Server[];
  /** Telegram proxy links from the subscription: MTProto (tg://proxy) and Web Proxy (t.me/webproxy). */
  telegram?: string[];
  /** Added by logging in to the panel's client portal; only the device token is kept. */
  account?: PortalAccount;
  /** A company profile: the panel allows only "Auto", and the app shows no servers. */
  restricted?: boolean;
  /** A restricted profile has servers to connect to, though none is listed. */
  connectable?: boolean;
}

export interface PortalAccount {
  base: string;
  login: string;
  token: string;
  /** The token was revoked (password changed, access revoked): the user has to log in again. */
  expired?: boolean;
}

/** The pseudo-server that lets the balancer pick the fastest one. */
export const AUTO_ID = 'auto';

export interface Settings {
  /**
   * Reality servers on Xray 26.9.8+ drop clients whose ClientHello lacks X25519MLKEM768,
   * which some fingerprints (ios, edge, android, random…) do not send; chrome does.
   */
  forceChromeFingerprint: boolean;
  /** Private networks (LAN, router) stay outside the tunnel. */
  bypassLan: boolean;
  /** Test every server's delay when the app opens and the VPN is off. */
  autoPing: boolean;
  /** Which apps use the VPN. */
  appMode: AppMode;
  /** Package names for appMode "include" / "exclude". */
  apps: string[];
  /** Russian sites and IPs go direct (geosite:category-ru, geoip:ru). */
  ruDirect: boolean;
  /** Ad and tracker domains are dropped (geosite:category-ads-all). */
  blockAds: boolean;
  /** The user's own entries per target; they come before the presets. */
  customRules: CustomRules;
  /** Resolver used through the tunnel. */
  dns: DnsProvider;
  /** DNS over HTTPS instead of plain UDP to the same resolver. */
  dnsOverHttps: boolean;
  /** Resolve and use IPv6 addresses too. */
  ipv6: boolean;
  /** Split the TLS ClientHello so DPI cannot read the server name in one packet. */
  fragment: boolean;
  /** Carry many connections over one to the server (not for Vision, XHTTP or Hysteria). */
  mux: boolean;
  /** Refresh subscriptions older than 12 hours when the app opens. */
  autoUpdate: boolean;
  /** How "Auto" picks a server: lowest delay, or every live server in turn. */
  balancer: BalancerStrategy;
  theme: ThemeMode;
  /** Colour preset shared with the We1ssBoard panel. */
  style: StylePreset;
  language: Language;
  /** Show the full exit IP instead of hiding its middle part. */
  showFullIp: boolean;
  /** "server": round trip to the server's own address; "full": a request through the server. */
  pingMode: PingMode;
  /** Losing the server blocks traffic instead of letting it go direct, until Disconnect. */
  killSwitch: boolean;
  /** Desktop only: system proxy (browsers) or a TUN for every program. */
  desktopMode: DesktopMode;
  /** macOS 26 and newer: the window is Liquid Glass (never in the AMOLED theme). */
  transparency: boolean;
  /** iOS: the user has read what data the app handles. */
  dataNoticeSeen: boolean;
}

export type DesktopMode = 'proxy' | 'vpn';

export type PingMode = 'server' | 'full';

export type BalancerStrategy = 'leastPing' | 'roundRobin';
export type ThemeMode = 'system' | 'light' | 'dark' | 'amoled';
export type Language = 'ru' | 'en';

export type DnsProvider = 'cloudflare' | 'google' | 'quad9';

export const DEFAULT_SETTINGS: Settings = {
  forceChromeFingerprint: true,
  bypassLan: true,
  autoPing: true,
  appMode: 'all',
  apps: [],
  ruDirect: false,
  blockAds: false,
  customRules: EMPTY_RULES,
  dns: 'cloudflare',
  dnsOverHttps: false,
  ipv6: false,
  fragment: false,
  mux: false,
  autoUpdate: true,
  balancer: 'leastPing',
  theme: 'system',
  style: 'ocean',
  language: 'ru',
  showFullIp: false,
  pingMode: 'server',
  killSwitch: false,
  desktopMode: 'proxy',
  transparency: true,
  dataNoticeSeen: false,
};
