import { t } from './i18n';
import { PortalError } from './portal';

/** A message for a failed portal login; base fills in where the user sets a temporary password. */
export function portalErrorText(err: unknown, base: string): string {
  if (!(err instanceof PortalError)) return (err as Error).message;
  switch (err.code) {
    case 'invalid_credentials':
      return t('loginInvalid');
    case 'too_many_attempts':
      return t('loginTooMany', { s: err.retryAfter ?? 60 });
    case 'must_change_password':
      return t('loginMustChange', { url: `${base}/portal` });
    case 'portal_off':
      return t('portalOff');
    case 'bad_address':
      return t('badAddress');
    case 'app_update_required':
      return t('appUpdateRequired');
    case 'directory_restricted':
      return t('directoryRestricted');
    case 'wrong_code':
      return t('codeWrong');
    case 'login_expired':
      return t('loginEnded');
    case 'email_unavailable':
      return t('codeNotMailed');
    default:
      return t('loginFailed', { code: err.code });
  }
}

/** A refresh failure as the user should read it: a revoked token is "Login needed". */
export function refreshErrorText(err: unknown): string {
  if (err instanceof PortalError) {
    if (err.code === 'unauthorized') return t('loginNeeded');
    if (err.code === 'app_update_required') return t('appUpdateRequired');
    if (err.code === 'directory_restricted') return t('directoryRestricted');
  }
  return (err as Error).message;
}

/** The desktop reports VPN mode problems as codes; everything else is already a message. */
export function vpnErrorText(error: string): string {
  switch (error) {
    case 'vpn-declined':
      return t('vpnModeDeclined');
    case 'vpn-no-pkexec':
      return t('vpnModeNoPkexec');
    case 'vpn-stale':
      return t('vpnStale');
    case 'config-rejected':
      return t('configRejected');
    case 'core-stopped':
      return t('coreStopped');
    default:
      return error;
  }
}
