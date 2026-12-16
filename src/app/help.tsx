import { Platform, ScrollView, StyleSheet, Text } from 'react-native';

import { Card, Muted } from '@/components/ui';
import { helpArticles } from '@/lib/help';
import { t } from '@/lib/i18n';
import { column } from '@/lib/layout';
import { usePalette } from '@/lib/theme';

export default function Help() {
  const p = usePalette();
  const articles = helpArticles(Platform.OS === 'web' ? 'desktop' : Platform.OS === 'ios' ? 'ios' : 'android');
  return (
    <ScrollView style={{ backgroundColor: p.bg }} contentContainerStyle={[styles.page, column]}>
      {articles.map((a) => (
        <Card key={a.id} style={styles.card}>
          <Text style={[styles.title, { color: p.text }]}>{t(a.title)}</Text>
          <Muted>{t(a.body)}</Muted>
        </Card>
      ))}
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  page: { padding: 16, gap: 12 },
  card: { gap: 6 },
  title: { fontSize: 16, fontWeight: '600' },
});
