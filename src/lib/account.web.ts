// Desktop: the portal login runs in Rust (rust/app-core/src/portal.rs); the device token never
// reaches this window.
import { lang } from './i18n';
import { call } from './native.web';
import type { HeldLogin, LoginStep } from './portal';
import { getState, removeProfile } from './store.web';
import type { Profile } from './types';

export { portalErrorText } from './errors';

/** Logs in to the panel's client portal; the password is sent once and never stored. */
export async function loginToPortal(address: string, login: string, password: string): Promise<LoginStep> {
  const answer = await call<{ id: string } | { held: HeldLogin }>('login', { address, login, password, language: lang });
  return 'held' in answer ? answer : { profile: await savedProfile(answer.id) };
}

/** Ends a held login with a code from the app or the mail, or with a recovery code. */
export async function verifyLogin(held: HeldLogin, code: string): Promise<Profile> {
  return savedProfile(await call<string>('verify_login', { held, code }));
}

export function resendLoginCode(held: HeldLogin): Promise<void> {
  return call('resend_login_code', { held });
}

async function savedProfile(id: string): Promise<Profile> {
  const profile = getState().profiles.find((p) => p.id === id);
  // The new state arrives as an event, which may come after this answer.
  return profile ?? (await call<{ state: { profiles: Profile[] } }>('snapshot')).state.profiles.find((p) => p.id === id)!;
}

/** Removes an account profile and signs its device out. */
export async function removeAccount(id: string): Promise<void> {
  removeProfile(id);
}
