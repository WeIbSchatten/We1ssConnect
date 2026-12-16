// releases are checked and installed in Rust, which installs only what it found itself.
import { useSyncExternalStore } from 'react';

import XrayVpn, { version } from 'xray-vpn';
import { call } from './native';

export interface Update {
  version: string;
  notes: string;
  url: string;
  size: number;
  page: string;
}

interface State {
  checking: boolean;
  checkedAt: number;
  update?: Update;
  error?: string;
  /** 0..1 while downloading. */
  progress?: number;
}

let state: State = { checking: false, checkedAt: 0 };
const listeners = new Set<() => void>();

function set(patch: Partial<State>) {
  state = { ...state, ...patch };
  listeners.forEach((l) => l());
}

export function useUpdater(): State {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => state,
  );
}

export function currentVersion(): string {
  return version;
}

export async function checkForUpdate(): Promise<Update | undefined> {
  if (state.checking) return state.update;
  set({ checking: true, error: undefined });
  try {
    const update = (await call<Update | null>('check_update')) ?? undefined;
    set({ update, checkedAt: Date.now() });
    return update;
  } catch (e) {
    set({ error: (e as Error).message, checkedAt: Date.now() });
    throw e;
  } finally {
    set({ checking: false });
  }
}

/** Checks once in a while on its own, quietly. */
export function autoCheck(): void {
  if (!XrayVpn.updates) return;
  if (Date.now() - state.checkedAt < 6 * 3600_000) return;
  checkForUpdate().catch(() => undefined);
}

export async function installUpdate(_update: Update): Promise<void> {
  const sub = XrayVpn.addListener('onDownload', ({ done, total }) =>
    set({ progress: total > 0 ? done / total : undefined }),
  );
  set({ progress: 0 });
  try {
    await call('install_update');
  } finally {
    sub.remove();
    set({ progress: undefined });
  }
}
