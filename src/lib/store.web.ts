// Desktop: the state lives in Rust (rust/app-core/src/state.rs), which saves it and decides what
// this window may see. Here is only the copy the screens draw from.
import { listen } from '@tauri-apps/api/event';
import { invoke } from '@tauri-apps/api/core';
import { useSyncExternalStore } from 'react';

import { savedState, type Snapshot } from '../../modules/xray-vpn/index.web';


import { AUTO_ID, DEFAULT_SETTINGS, type Profile, type Server, type Settings } from './types';

interface State {
  profiles: Profile[];
  selectedId: string | null;
  settings: Settings;
}

let state: State = (savedState as State | undefined) ?? { profiles: [], selectedId: null, settings: DEFAULT_SETTINGS };

// Changing the language reloads the page, and the reloaded page starts from the first snapshot.
const LANGUAGE = 'language';
const language = sessionStorage.getItem(LANGUAGE) as Settings['language'] | null;
if (language) state = { ...state, settings: { ...state.settings, language } };
const listeners = new Set<() => void>();

function show(next: State) {
  state = next;
  listeners.forEach((l) => l());
}

void listen<State>('state', (e) => show(e.payload));
// A reloaded page still carries the first snapshot.
void invoke<Snapshot>('snapshot').then((now) => show(now.state as State), () => undefined);

let saving: Promise<unknown> = Promise.resolve();

/** Draws the change at once and sends it in turn; a refusal brings Rust's state back. */
function change(next: Partial<State>, command: string, args: Record<string, unknown>) {
  show({ ...state, ...next });
  saving = saving
    .then(() => invoke(command, args))
    .catch(async () => show((await invoke<Snapshot>('snapshot')).state as State))
    .catch(() => undefined);
}

/** Resolves once Rust has every change made so far, so what follows uses them. */
export function saved(): Promise<unknown> {
  return saving;
}

export function getState(): State {
  return state;
}

export function useStore<T>(select: (s: State) => T): T {
  return useSyncExternalStore(
    (l) => {
      listeners.add(l);
      return () => listeners.delete(l);
    },
    () => select(state),
  );
}

export function allServers(s: State = state): Server[] {
  return s.profiles.flatMap((p) => p.servers);
}

export function isAuto(s: State = state): boolean {
  return s.selectedId === AUTO_ID;
}

/** The chosen server; undefined in automatic mode or when there are no servers. */
export function selectedServer(s: State = state): Server | undefined {
  return allServers(s).find((x) => x.id === s.selectedId);
}

/** Whether there is anything to connect to, hidden servers included. */
export function hasServers(s: State = state): boolean {
  return s.profiles.some((p) => p.servers.length > 0 || p.connectable);
}

export function selectServer(id: string) {
  change({ selectedId: id }, 'select_server', { id });
}

export function removeProfile(id: string) {
  change({ profiles: state.profiles.filter((p) => p.id !== id) }, 'remove_profile', { id });
}

export function removeServer(id: string) {
  const without = (p: Profile) => ({ ...p, servers: p.servers.filter((s) => s.id !== id) });
  change({ profiles: state.profiles.map(without) }, 'remove_server', { id });
}

export function updateSettings(patch: Partial<Settings>) {
  if (patch.language) sessionStorage.setItem(LANGUAGE, patch.language);
  change({ settings: { ...state.settings, ...patch } }, 'update_settings', { patch });
}
