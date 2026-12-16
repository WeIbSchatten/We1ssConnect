// Commands to the logic in Rust (rust/app-core/src/app.rs), with its errors as the screens need them.
import { invoke } from 'xray-vpn';

import { t } from './i18n';
import { PortalError } from './portal';

interface NativeError {
  code: string;
  message: string;
  retryAfter?: number;
}

/** Rust reports a code and a message; the screens want an Error they can show. */
export function toError(err: unknown): Error {
  if (typeof err === 'string') return new Error(err);
  const { code, message, retryAfter } = err as NativeError;
  switch (code) {
    case 'network':
    case 'io':
    case 'other':
    case 'core':
      return new Error(message);
    case 'vpn-declined':
      return new Error(t('updateDeclined'));
    case 'vpn_denied':
      return new Error(t('vpnDenied'));
    case 'no_servers_yet':
      return new Error(t('noServers'));
    case 'ping_stop_first':
      return new Error(t('pingStopFirst'));
    case 'no_servers':
    case 'empty':
      return new Error(t('nothingToAdd'));
    default:
      return new PortalError(code, retryAfter);
  }
}

export async function call<T = void>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (err) {
    throw toError(err);
  }
}
