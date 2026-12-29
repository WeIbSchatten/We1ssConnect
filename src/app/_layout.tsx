import { Onest_400Regular, Onest_500Medium, Onest_600SemiBold, Onest_700Bold, useFonts } from '@expo-google-fonts/onest';
import Ionicons from '@expo/vector-icons/Ionicons';
import { DefaultTheme, Stack, ThemeProvider } from 'expo-router';
import { StatusBar } from 'expo-status-bar';
import { useEffect, useMemo } from 'react';
import { Platform } from 'react-native';
import XrayVpn from 'xray-vpn';

import { DataNotice } from '@/components/DataNotice';
import { Backdrop } from '@/components/Glass';
import { DialogHost } from '@/components/dialog';
import '@/lib/desktopStyle';
import { glassCards, pageColor } from '@/lib/glass';
import { lang, t } from '@/lib/i18n';
import { useStore } from '@/lib/store';
import { useIsLight, usePalette } from '@/lib/theme';

// Notifications and the quick settings tile are drawn natively and read this.
XrayVpn.setLanguage?.(lang);

// WebKitGTK loses the answer for a font when the next one joins the page, and icons that wait for
// it stay empty. Registered before the first render, the icon font counts as loaded at once.
if (Platform.OS === 'web') void Ionicons.loadFont().catch(() => undefined);

export default function RootLayout() {
  const p = usePalette();
  const light = useIsLight();
  const page = pageColor(p);
  const noticeSeen = useStore((s) => s.settings.dataNoticeSeen);
  useEffect(() => {
    if (Platform.OS === 'web') document.body.style.backgroundColor = page;
  }, [page]);
  // The navigation paints its own background under every screen.
  const navigation = useMemo(() => ({ ...DefaultTheme, colors: { ...DefaultTheme.colors, background: p.bg } }), [p.bg]);
  // Bundled, so this resolves within a frame or two; until then the screen keeps its background.
  // A desktop webview draws with a fallback meanwhile: WebKitGTK may never report a loaded font.
  const [fonts, fontError] = useFonts({ Onest_400Regular, Onest_500Medium, Onest_600SemiBold, Onest_700Bold });
  if (!fonts && !fontError && Platform.OS !== 'web') return null;
  // Apple wants a VPN app to say what data it handles before any use, so no screen exists until then.
  if (Platform.OS === 'ios' && !noticeSeen) {
    return (
      <>
        <StatusBar style={light ? 'dark' : 'light'} />
        <Backdrop>
          <DataNotice />
        </Backdrop>
      </>
    );
  }
  return (
    <ThemeProvider value={navigation}>
      <StatusBar style={light ? 'dark' : 'light'} />
      <Stack
        // Under each screen, not under all: one slides over the other.
        screenLayout={({ children }) => <Backdrop>{children}</Backdrop>}
        screenOptions={{
          headerStyle: { backgroundColor: glassCards ? page : p.bg },
          headerTintColor: p.text,
          headerShadowVisible: false,
          headerBackButtonDisplayMode: 'minimal',
          contentStyle: { backgroundColor: p.bg },
        }}>
        <Stack.Screen name="(tabs)" options={{ title: 'We1ssConnect', headerShown: false }} />
        <Stack.Screen name="add" options={{ title: t('add'), presentation: 'modal' }} />
        <Stack.Screen name="apps" options={{ title: t('perApp') }} />
        <Stack.Screen name="rules" options={{ title: t('rules') }} />
        <Stack.Screen name="profile" options={{ title: t('subscription') }} />
        <Stack.Screen name="scan" options={{ title: t('scanQr') }} />
        <Stack.Screen name="help" options={{ title: t('help') }} />
      </Stack>
      <DialogHost />
    </ThemeProvider>
  );
}
