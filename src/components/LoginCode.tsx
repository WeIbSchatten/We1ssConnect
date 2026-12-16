import { useEffect, useState } from 'react';
import { ActivityIndicator, StyleSheet, Text, TextInput, View } from 'react-native';

import { alert } from '@/components/dialog';
import { Button, Muted } from '@/components/ui';
import { portalErrorText, resendLoginCode, verifyLogin } from '@/lib/account';
import { t } from '@/lib/i18n';
import { PortalError, type HeldLogin } from '@/lib/portal';
import { usePalette } from '@/lib/theme';
import type { Profile } from '@/lib/types';

/** The server mails a client at most one code a minute. */
const MAIL_PAUSE = 60;

/** The second step of a portal login: a code from the app or the mail, or a recovery code. */
export function LoginCode({
  held,
  onDone,
  onBack,
}: {
  held: HeldLogin;
  onDone: (profile: Profile) => void;
  onBack: () => void;
}) {
  const p = usePalette();
  const byMail = held.method === 'email';
  const notMailed = byMail && held.error !== 'two_factor_required';
  const [recovery, setRecovery] = useState(notMailed);
  const [code, setCode] = useState('');
  const [busy, setBusy] = useState(false);
  const [wait, setWait] = useState(byMail ? MAIL_PAUSE : 0);

  useEffect(() => {
    if (wait <= 0) return;
    const timer = setTimeout(() => setWait(wait - 1), 1000);
    return () => clearTimeout(timer);
  }, [wait]);

  async function run(action: () => Promise<void>) {
    setBusy(true);
    try {
      await action();
    } catch (e) {
      alert(t('logIn'), portalErrorText(e, held.base));
      if (e instanceof PortalError && e.code === 'login_expired') onBack();
    } finally {
      setBusy(false);
    }
  }

  const submit = () => {
    if (code.trim() && !busy) void run(async () => onDone(await verifyLogin(held, code)));
  };
  const send = () =>
    run(async () => {
      try {
        await resendLoginCode(held);
        setWait(MAIL_PAUSE);
      } catch (e) {
        if (e instanceof PortalError && e.retryAfter) setWait(e.retryAfter);
        throw e;
      }
    });

  const hint = recovery
    ? t(notMailed ? 'codeNotMailed' : 'codeRecoveryHint')
    : byMail
      ? t('codeMailed', { email: held.emailHint })
      : t('codeFromApp');

  return (
    <>
      <Text style={[styles.title, { color: p.text }]}>{t('codeTitle')}</Text>
      <Muted>{hint}</Muted>
      <TextInput
        key={recovery ? 'recovery' : 'code'}
        value={code}
        onChangeText={setCode}
        onSubmitEditing={submit}
        autoFocus
        autoCapitalize="none"
        autoCorrect={false}
        autoComplete={recovery ? 'off' : 'one-time-code'}
        inputMode={recovery ? 'text' : 'numeric'}
        placeholder={t(recovery ? 'codeRecovery' : 'code')}
        placeholderTextColor={p.text3}
        style={[styles.code, { color: p.text, backgroundColor: p.surface, borderColor: p.border }]}
      />
      {busy ? (
        <ActivityIndicator color={p.accent} />
      ) : (
        <View style={styles.buttons}>
          <Button title={t('logIn')} onPress={submit} disabled={!code.trim()} />
          {byMail && !recovery && (
            <Button
              title={wait > 0 ? `${t('codeResend')} (${wait})` : t('codeResend')}
              kind="secondary"
              disabled={wait > 0}
              onPress={send}
            />
          )}
          <Button
            title={t(recovery ? 'codeUseUsual' : 'codeUseRecovery')}
            kind="secondary"
            onPress={() => {
              setRecovery(!recovery);
              setCode('');
            }}
          />
          <Button title={t('back')} kind="secondary" onPress={onBack} />
        </View>
      )}
    </>
  );
}

const styles = StyleSheet.create({
  title: { fontSize: 18, fontWeight: '600' },
  code: {
    borderRadius: 12,
    borderWidth: StyleSheet.hairlineWidth,
    paddingHorizontal: 12,
    paddingVertical: 10,
    fontSize: 18,
    letterSpacing: 2,
  },
  buttons: { gap: 10 },
});
