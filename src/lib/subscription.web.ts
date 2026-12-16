// Desktop: subscriptions are downloaded and read in Rust (rust/app-core/src/subscription.rs).
import { refreshErrorText } from './errors';
import { t } from './i18n';
import { call, toError } from './native.web';
import { getState } from './store.web';
import type { Server } from './types';

export { refreshErrorText } from './errors';
export { telegramLabel } from './telegram';

/**
 * Adds a subscription URL, or share links as a group of their own; returns how many servers were
 * added. name labels the group (a subscription's own title is used when it has one).
 */
export function addFromText(text: string, name?: string): Promise<number> {
  const groups = getState().profiles.filter((p) => !p.url && !p.account).length;
  return call<number>('add_from_text', { text, name, groupName: t('keysGroup', { n: groups + 1 }) });
}

/** Re-downloads one subscription. */
export function refreshProfile(id: string): Promise<void> {
  return call('refresh_profile', { id });
}

export async function refreshAll(): Promise<void> {
  const failures = await call<{ name: string; error: unknown }[]>('refresh_all');
  if (failures.length) throw new Error(failures.map((f) => `${f.name}: ${refreshErrorText(toError(f.error))}`).join('\n'));
}

/** Quietly refreshes subscriptions not updated for 12 hours. */
export function refreshStale(): Promise<void> {
  return call('refresh_stale').catch(() => undefined);
}

/** A server as a share link (vless://…), for copying or a QR code. */
export function shareLink(server: Server): Promise<string> {
  return call<string>('share_link', { id: server.id });
}
