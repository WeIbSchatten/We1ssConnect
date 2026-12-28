import type { ReactNode } from 'react';
import { Pressable, StyleSheet, Text, View } from 'react-native';

import { Muted } from '@/components/ui';
import { t } from '@/lib/i18n';
import { CANS, ENERGY_EDITIONS, PALETTES, PLAIN_PRESETS, type StylePreset } from '@/lib/palettes';
import { FONT, useIsLight, usePalette } from '@/lib/theme';

const NAMES: Record<StylePreset, Parameters<typeof t>[0]> = {
  ocean: 'styleOcean',
  emerald: 'styleEmerald',
  pastel: 'stylePastel',
  mono: 'styleMono',
  obsidian: 'styleObsidian',
  classic: 'styleClassic',
  sugarfree: 'styleSugarfree',
  winter: 'styleWinter',
  coconut: 'styleCoconut',
  tropical: 'styleTropical',
  red: 'styleRed',
};

/** The colour presets as samples: a screen in small, and a can for each edition of Energy. */
export function StylePicker({ value, onChange }: { value: StylePreset; onChange: (v: StylePreset) => void }) {
  const p = usePalette();
  const light = useIsLight();
  const option = (style: StylePreset, picture: ReactNode) => {
    const chosen = style === value;
    return (
      <Pressable
        key={style}
        onPress={() => onChange(style)}
        accessibilityRole="radio"
        accessibilityState={{ checked: chosen }}
        accessibilityLabel={t(NAMES[style])}
        style={styles.option}>
        <View style={[styles.frame, { borderColor: chosen ? p.accent : 'transparent' }]}>{picture}</View>
        <Text
          numberOfLines={1}
          style={{ color: chosen ? p.text : p.text2, fontSize: 12, fontFamily: chosen ? FONT.semibold : FONT.medium }}>
          {t(NAMES[style])}
        </Text>
      </Pressable>
    );
  };
  return (
    <View style={{ gap: 12 }} accessibilityRole="radiogroup">
      <View style={styles.grid}>
        {PLAIN_PRESETS.map((style) => {
          const sample = light ? PALETTES[style].light : PALETTES[style].dark;
          return option(
            style,
            <View style={[styles.sample, { backgroundColor: sample.bg, borderColor: p.borderStrong }]}>
              <View style={[styles.card, { backgroundColor: sample.surface2 }]}>
                <View style={[styles.line, { backgroundColor: sample.text2 }]} />
              </View>
              <View style={[styles.dot, { backgroundColor: sample.accent }]} />
            </View>,
          );
        })}
      </View>
      <Muted>{t('energy')}</Muted>
      <View style={styles.grid}>
        {ENERGY_EDITIONS.map((style) =>
          option(
            style,
            <View style={[styles.sample, styles.shelf, { backgroundColor: p.surface2, borderColor: p.borderStrong }]}>
              <View style={[styles.can, { borderColor: p.borderStrong }]}>
                {CANS[style].map((color) => (
                  <View key={color} style={{ flex: 1, backgroundColor: color }} />
                ))}
              </View>
            </View>,
          ),
        )}
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  grid: { flexDirection: 'row', flexWrap: 'wrap', rowGap: 10, marginHorizontal: -4 },
  option: { width: '25%', alignItems: 'center', gap: 4, paddingHorizontal: 2 },
  frame: { alignSelf: 'stretch', borderWidth: 2, borderRadius: 14, padding: 2 },
  sample: {
    height: 44,
    borderRadius: 10,
    borderWidth: StyleSheet.hairlineWidth,
    flexDirection: 'row',
    alignItems: 'center',
    gap: 6,
    paddingHorizontal: 8,
  },
  shelf: { justifyContent: 'center' },
  can: { width: 19, height: 34, borderRadius: 5, borderWidth: StyleSheet.hairlineWidth, overflow: 'hidden' },
  card: { flex: 1, height: 20, borderRadius: 6, justifyContent: 'center', paddingHorizontal: 5 },
  line: { height: 3, borderRadius: 2, width: '70%' },
  dot: { width: 16, height: 16, borderRadius: 8 },
});
