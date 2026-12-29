import { Pressable, StyleSheet, Text, View } from 'react-native';

import { Muted } from '@/components/ui';
import { t } from '@/lib/i18n';
import { ENERGY_EDITIONS, PLAIN_PRESETS, SWATCHES, type StylePreset } from '@/lib/palettes';
import { FONT, usePalette } from '@/lib/theme';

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

/** The colour presets as swatches. Each row fills the card, whatever the number of its presets. */
export function StylePicker({ value, onChange }: { value: StylePreset; onChange: (v: StylePreset) => void }) {
  const p = usePalette();
  const row = (presets: StylePreset[]) => (
    <View style={styles.row}>
      {presets.map((style) => {
        const chosen = style === value;
        return (
          <Pressable
            key={style}
            onPress={() => onChange(style)}
            accessibilityRole="radio"
            accessibilityState={{ checked: chosen }}
            accessibilityLabel={t(NAMES[style])}
            style={styles.option}>
            <View style={[styles.ring, { borderColor: chosen ? p.accent : 'transparent' }]}>
              <View style={[styles.swatch, { borderColor: p.borderStrong }]}>
                {SWATCHES[style].map((color) => (
                  <View key={color} style={{ flex: 1, backgroundColor: color }} />
                ))}
              </View>
            </View>
            <Text
              numberOfLines={2}
              maxFontSizeMultiplier={1.15}
              style={[styles.name, { color: chosen ? p.text : p.text2, fontFamily: chosen ? FONT.semibold : FONT.medium }]}>
              {t(NAMES[style])}
            </Text>
          </Pressable>
        );
      })}
    </View>
  );
  return (
    <View style={{ gap: 10 }} accessibilityRole="radiogroup">
      {row(PLAIN_PRESETS)}
      <Muted>{t('energy')}</Muted>
      {row(ENERGY_EDITIONS)}
    </View>
  );
}

const styles = StyleSheet.create({
  // The rings reach out of the row, so that the swatches line up with the controls around them.
  row: { flexDirection: 'row', gap: 2, marginHorizontal: -4 },
  option: { flex: 1, alignItems: 'center', gap: 4 },
  ring: { alignSelf: 'stretch', borderWidth: 2, borderRadius: 16, padding: 2 },
  swatch: { height: 54, borderRadius: 12, borderWidth: StyleSheet.hairlineWidth, overflow: 'hidden' },
  name: { fontSize: 11, lineHeight: 14, textAlign: 'center' },
});
