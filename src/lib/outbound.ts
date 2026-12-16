// How the screens show a server; its Xray config is built in Rust (rust/app-core/src/config.rs).
import type { XrayOutbound } from './types';

const SERVER_PREFIX = 's-';

/** Servers are tagged "s-<id>" in the running tunnel. */
export function serverIdFromTag(tag: string): string | undefined {
  return tag.startsWith(SERVER_PREFIX) ? tag.slice(SERVER_PREFIX.length) : undefined;
}

export function serverAddress(outbound: XrayOutbound): string {
  const s = outbound.settings ?? {};
  const pick = (v: unknown) => (v && typeof v === 'object' ? (v as Record<string, unknown>) : undefined);
  const flat = s as { address?: string; port?: number | string };
  const nested =
    pick((s.vnext as unknown[] | undefined)?.[0]) ?? pick((s.servers as unknown[] | undefined)?.[0]);
  const host = flat.address ?? (nested?.address as string | undefined);
  if (!host) return '';
  // Xray's link converter leaves an IPv6 address in its brackets.
  const bare = host.replace(/^\[(.*)\]$/, '$1');
  const port = Number(flat.port ?? nested?.port);
  return `${bare.includes(':') ? `[${bare}]` : bare}:${Number.isFinite(port) && port > 0 ? port : 443}`;
}

export function protocolLabel(outbound: XrayOutbound): string {
  const security = outbound.streamSettings?.security;
  const proto = outbound.protocol === 'hysteria' ? 'hysteria2' : outbound.protocol;
  return security && security !== 'none' ? `${proto} · ${security}` : proto;
}
