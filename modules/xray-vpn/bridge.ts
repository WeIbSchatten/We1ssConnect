// Phones: the way to the logic in Rust (rust/mobile), through XrayVpnModule.kt and XrayVpnModule.swift.
import { requireNativeModule, type EventSubscription } from 'expo';
import { Platform } from 'react-native';

import type { InstalledApp, Snapshot, SystemParts } from './types';

interface Native {
  snapshot(): string;
  /** A command and its arguments as JSON; the answer is {"ok": value} or {"error": {…}}. */
  call(command: string, args: string): Promise<string>;
  addListener(event: 'onEvent', listener: (e: { name: string; data: string }) => void): EventSubscription;
  shareLog(): void;
}

interface AndroidNative extends Native {
  setLanguage(language: string): void;
  installedApps(): Promise<InstalledApp[]>;
  appIcon(packageName: string): Promise<string | null>;
  backgroundAllowed(): boolean;
  allowBackground(): void;
  openVpnSettings(): void;
}

const native = requireNativeModule<Native>('XrayVpn');

function read<T>(answer: string): T {
  const { ok, error } = JSON.parse(answer) as { ok?: T; error?: unknown };
  // The error is what Rust reports on the desktop too: {code, message, retryAfter}.
  if (error) throw error;
  return ok as T;
}

export async function invoke<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  return read<T>(await native.call(command, JSON.stringify(args ?? {})));
}

export function listen<T>(event: string, cb: (payload: T) => void): () => void {
  const sub = native.addListener('onEvent', (e) => {
    if (e.name === event) cb(JSON.parse(e.data) as T);
  });
  return () => sub.remove();
}

function first(): Snapshot | undefined {
  try {
    return read<Snapshot>(native.snapshot());
  } catch {
    // The screens open empty, and every command says what is wrong.
    return undefined;
  }
}

export const initial = first();

function androidParts(android: AndroidNative): SystemParts {
  return {
    updates: true,
    setLanguage: (language) => android.setLanguage(language),
    installedApps: () => android.installedApps(),
    appIcon: (id) => android.appIcon(id),
    backgroundAllowed: () => android.backgroundAllowed(),
    allowBackground: () => android.allowBackground(),
    openVpnSettings: () => android.openVpnSettings(),
    shareLog: () => android.shareLog(),
  };
}

/** iOS has no per-app routing for ordinary VPNs, and no app may update itself. */
export const system: SystemParts =
  Platform.OS === 'ios'
    ? { updates: false, shareLog: () => native.shareLog() }
    : androidParts(native as AndroidNative);
