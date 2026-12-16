import type { Profile } from './types';

/** A login whose password was right and which waits for a code. */
export interface HeldLogin {
  base: string;
  login: string;
  challenge: string;
  method: 'totp' | 'email';
  emailHint: string;
  /** two_factor_required, or why the code was not mailed; a recovery code works anyway. */
  error: string;
}

export type LoginStep = { profile: Profile } | { held: HeldLogin };

/** Where the portal is, from whatever the user typed; Rust finds it the same way to log in. */
export function portalBase(input: string): string {
  let value = input.trim();
  if (!value) throw new Error('empty address');
  if (!/^https?:\/\//i.test(value)) value = `https://${value}`;
  const url = new URL(value);
  const path = url.pathname.replace(/\/+$/, '').replace(/\/portal$/i, '').replace(/\/+$/, '');
  return `${url.origin}${path}`;
}

/** A refusal with a code, such as invalid_credentials, unauthorized or portal_off. */
export class PortalError extends Error {
  readonly code: string;
  readonly retryAfter?: number;

  constructor(code: string, retryAfter?: number) {
    super(code);
    this.name = 'PortalError';
    this.code = code;
    this.retryAfter = retryAfter;
  }
}
