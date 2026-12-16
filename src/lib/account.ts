import Constants from 'expo-constants';
import { Platform } from 'react-native';
import XrayVpn from 'xray-vpn';

import { lang } from './i18n';
import { portalBase, portalErrorFrom, request, type Fetched, type HeldLogin, type LoginStep } from './portal';
import { getState, removeProfile, upsertProfile } from './store';
import { fetchSubscription } from './subscription';
import type { Profile } from './types';

export { portalErrorText } from './errors';

const JSON_HEADERS = { 'Content-Type': 'application/json' };

/**
 * Logs in to the panel's client portal and saves its subscription as a profile; the password is
 * sent once and never stored. Logging in again with the same server and login refreshes that profile.
 */
export async function loginToPortal(address: string, login: string, password: string): Promise<LoginStep> {
  let base = portalBase(address);
  const body = JSON.stringify({
    login: login.trim(),
    password,
    client: 'app',
    device: deviceLabel(XrayVpn.deviceName?.() ?? Constants.deviceName, Platform.OS),
  });
  const post = (root: string) => request('POST', `${root}/portal/api/login`, { headers: { ...JSON_HEADERS, 'Accept-Language': lang }, body });
  let res = await post(base);
  // A pasted subscription link carries the subscription path; the portal sits at the server root.
  const origin = new URL(base).origin;
  if (res.status === 404 && origin !== base) {
    base = origin;
    res = await post(base);
  }
  const held = heldLogin(res, base, login.trim());
  return held ? { held } : { profile: await finishLogin(res, base, login.trim()) };
}

function heldLogin(res: Fetched, base: string, login: string): HeldLogin | undefined {
  try {
    const { challenge, method, emailHint, error } = JSON.parse(res.body) as HeldLogin;
    return challenge && (method === 'totp' || method === 'email')
      ? { base, login, challenge, method, emailHint, error }
      : undefined;
  } catch {
    return undefined;
  }
}

/** Ends a held login with a code from the app or the mail, or with a recovery code. */
export async function verifyLogin(held: HeldLogin, code: string): Promise<Profile> {
  const body = JSON.stringify({ challenge: held.challenge, code: code.trim() });
  const res = await request('POST', `${held.base}/portal/api/login/verify`, { headers: JSON_HEADERS, body });
  return finishLogin(res, held.base, held.login);
}

export async function resendLoginCode(held: HeldLogin): Promise<void> {
  const body = JSON.stringify({ challenge: held.challenge });
  const res = await request('POST', `${held.base}/portal/api/login/resend`, { headers: JSON_HEADERS, body });
  if (res.status !== 204) throw portalErrorFrom(res);
}

async function finishLogin(res: Fetched, base: string, login: string): Promise<Profile> {
  if (res.status !== 200) throw portalErrorFrom(res);
  const { token } = JSON.parse(res.body) as { token: string };

  const existing = getState().profiles.find(
    (p) => p.account?.base === base && p.account.login.toLowerCase() === login.toLowerCase(),
  );
  const account = { base, login: existing?.account?.login ?? login, token };
  const profile = await fetchSubscription(`${base}/portal/api/sub`, existing, account);
  upsertProfile(profile);
  if (existing?.account && existing.account.token !== token) void signOut(existing.account);
  return profile;
}

// The server caps device names at 64 bytes; a longer UTF-8 name would fail the whole login.
export function deviceLabel(name: string | null | undefined, os: string): string {
  const label = name || (os === 'web' ? 'We1ssConnect desktop' : os);
  const bytes = new TextEncoder();
  let out = '';
  for (const ch of label) {
    if (bytes.encode(out + ch).length > 64) break;
    out += ch;
  }
  return out;
}

function signOut(account: { base: string; token: string }): Promise<unknown> {
  return request('POST', `${account.base}/portal/api/logout`, {
    headers: { Authorization: `Bearer ${account.token}` },
  }).catch(() => undefined);
}

/** Removes an account profile and signs its device out; an unreachable server does not block it. */
export async function removeAccount(id: string): Promise<void> {
  const profile = getState().profiles.find((p) => p.id === id);
  removeProfile(id);
  if (profile?.account) await signOut(profile.account);
}

