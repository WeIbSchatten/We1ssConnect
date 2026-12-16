// Windows and Linux: the way to the logic in Rust, through the Tauri app (rust/desktop).
import { invoke as tauri } from '@tauri-apps/api/core';
import { listen as subscribe } from '@tauri-apps/api/event';

import type { Snapshot, SystemParts } from './types';

export function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return tauri<T>('call', { command, args: args ?? {} });
}

/** Subscribes before the listener is confirmed, and drops it even when dropped that early. */
export function listen<T>(event: string, cb: (payload: T) => void): () => void {
  const stop = subscribe<T>(event, (e) => cb(e.payload));
  return () => void stop.then((off) => off());
}

/** What rust/desktop/src/window.rs puts into the page before any script runs. */
export const initial = (window as unknown as { __WE1SS__?: Snapshot }).__WE1SS__;

export const system: SystemParts = {
  // The tray reads the settings itself.
  setLanguage: () => undefined,
  installedApps: async () => [],
  appIcon: async () => null,
  vpnModeAvailable: () => tauri<{ ok: boolean; reason: string }>('vpn_mode_available'),
  openUrl: (url) => tauri<void>('open_url', { url }),
};
