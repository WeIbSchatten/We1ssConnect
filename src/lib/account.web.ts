// Desktop: the portal login runs in Rust (rust/app-core/src/portal.rs); the device token never
// reaches this window.
import { call } from './native.web';
import { getState, removeProfile } from './store.web';
import type { Profile } from './types';

export { portalErrorText } from './errors';

/** Logs in to the panel's client portal; the password is sent once and never stored. */
export async function loginToPortal(address: string, login: string, password: string): Promise<Profile> {
  const id = await call<string>('login', { address, login, password });
  const profile = getState().profiles.find((p) => p.id === id);
  // The new state arrives as an event, which may come after this answer.
  return profile ?? (await call<{ state: { profiles: Profile[] } }>('snapshot')).state.profiles.find((p) => p.id === id)!;
}

/** Removes an account profile and signs its device out. */
export async function removeAccount(id: string): Promise<void> {
  removeProfile(id);
}
