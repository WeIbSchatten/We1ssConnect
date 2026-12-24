import Ionicons from '@expo/vector-icons/Ionicons';
import { Linking, Pressable, ScrollView, StyleSheet, Text, View } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';

import { BrandMark } from '@/components/BrandMark';
import { Button, Card, Muted, type IconName } from '@/components/ui';
import { docsUrl, t } from '@/lib/i18n';
import { column } from '@/lib/layout';
import { updateSettings } from '@/lib/store';
import { FONT, usePalette } from '@/lib/theme';

const POINTS: { icon: IconName; title: Parameters<typeof t>[0]; text: Parameters<typeof t>[0] }[] = [
  { icon: 'person-outline', title: 'noticeLogin', text: 'noticeLoginText' },
  { icon: 'shield-checkmark-outline', title: 'noticeVpn', text: 'noticeVpnText' },
  { icon: 'eye-off-outline', title: 'noticeTracking', text: 'noticeTrackingText' },
  { icon: 'globe-outline', title: 'noticeServices', text: 'noticeServicesText' },
];

/** What data the app handles; shown once, before anything else. */
export function DataNotice() {
  const p = usePalette();
  const insets = useSafeAreaInsets();
  return (
    <View style={{ flex: 1, backgroundColor: p.bg, paddingTop: insets.top, paddingBottom: insets.bottom + 12 }}>
      <ScrollView contentContainerStyle={[styles.page, column]}>
        <BrandMark size={48} />
        <Text accessibilityRole="header" style={[styles.title, { color: p.text }]}>
          {t('noticeTitle')}
        </Text>
        <Card style={styles.card}>
          {POINTS.map(({ icon, title, text }) => (
            <View key={title} style={styles.point}>
              <View style={[styles.icon, { backgroundColor: p.accentSoft }]}>
                <Ionicons name={icon} size={18} color={p.accent} />
              </View>
              <View style={{ flex: 1, gap: 2 }}>
                <Text style={{ color: p.text, fontSize: 15, fontFamily: FONT.medium }}>{t(title)}</Text>
                <Muted>{t(text)}</Muted>
              </View>
            </View>
          ))}
        </Card>
      </ScrollView>
      <View style={[styles.actions, column]}>
        <Pressable
          accessibilityRole="link"
          onPress={() => void Linking.openURL(docsUrl('help/privacy/'))}
          style={styles.link}>
          <Text style={{ color: p.accent, fontSize: 15, fontFamily: FONT.medium }}>{t('privacy')}</Text>
        </Pressable>
        <Button title={t('noticeContinue')} onPress={() => updateSettings({ dataNoticeSeen: true })} />
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  page: { flexGrow: 1, justifyContent: 'center', padding: 16, gap: 16 },
  title: { fontSize: 26, lineHeight: 32, fontWeight: '700' },
  card: { gap: 16 },
  point: { flexDirection: 'row', gap: 12 },
  icon: { width: 32, height: 32, borderRadius: 9, alignItems: 'center', justifyContent: 'center' },
  actions: { paddingHorizontal: 16, gap: 4 },
  link: { alignItems: 'center', paddingVertical: 12 },
});
