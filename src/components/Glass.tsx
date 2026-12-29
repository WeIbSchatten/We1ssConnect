// Liquid Glass on iPhone and iPad. Everywhere else these are plain views.
import { GlassView } from 'expo-glass-effect';
import type { ReactNode } from 'react';
import { StyleSheet, useWindowDimensions, View, type StyleProp, type ViewStyle } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import Svg, { Defs, RadialGradient, Rect, Stop } from 'react-native-svg';

import { glassCards, pageColor } from '@/lib/glass';
import { useCardGlass, usePalette } from '@/lib/theme';

/** A card's background: glass, or the theme's surface with a border. */
export function Surface({ children, style }: { children?: ReactNode; style?: StyleProp<ViewStyle> }) {
  const p = usePalette();
  const scheme = useCardGlass();
  if (!scheme) return <View style={[{ backgroundColor: p.surface, borderColor: p.border }, style]}>{children}</View>;
  return (
    <GlassView colorScheme={scheme} tintColor={p.surface} style={[{ borderColor: 'transparent' }, style, styles.glass]}>
      {children}
    </GlassView>
  );
}

/** Soft spots of the theme's colours: x, y and size as parts of the screen. */
const SPOTS = [
  { x: 0.1, y: 0.3, size: 0.28, chart: 0, opacity: 0.5 },
  { x: 0.95, y: 0.5, size: 0.3, chart: 1, opacity: 0.4 },
  { x: 0.25, y: 0.88, size: 0.32, chart: 0, opacity: 0.45 },
] as const;

/** What the glass of a screen lies on. The top stays plain, so that the title bar joins it. */
export function Backdrop({ children }: { children: ReactNode }) {
  const p = usePalette();
  const scheme = useCardGlass();
  const { width, height } = useWindowDimensions();
  if (!glassCards) return children;
  // The same tree with and without glass, so that the switch does not start the screens over.
  return (
    <View style={{ flex: 1, backgroundColor: pageColor(p) }}>
      <View style={StyleSheet.absoluteFill} pointerEvents="none">
        {scheme && (
          <Svg width={width} height={height}>
            <Defs>
              {SPOTS.map((spot, i) => (
                <RadialGradient
                  key={i}
                  id={`spot${i}`}
                  gradientUnits="userSpaceOnUse"
                  cx={spot.x * width}
                  cy={spot.y * height}
                  r={spot.size * height}>
                  <Stop offset="0" stopColor={p.chart[spot.chart]} stopOpacity={spot.opacity} />
                  <Stop offset="1" stopColor={p.chart[spot.chart]} stopOpacity={0} />
                </RadialGradient>
              ))}
            </Defs>
            {SPOTS.map((_, i) => (
              <Rect key={i} width={width} height={height} fill={`url(#spot${i})`} />
            ))}
          </Svg>
        )}
      </View>
      {children}
    </View>
  );
}

const BAR = { height: 62, side: 20, width: 420 };

/** The tab bar as a glass pill over the page; nothing where the bar is a plain one. */
export function useGlassBar(): ViewStyle | undefined {
  const scheme = useCardGlass();
  const insets = useSafeAreaInsets();
  const { width, height } = useWindowDimensions();
  if (!scheme) return undefined;
  const side = Math.max(BAR.side, (width - BAR.width) / 2);
  // Labels stand under the icons only here, and such items start at the bar's top, not in its middle.
  const labelsBelow = width < 768 && width <= height;
  return {
    position: 'absolute',
    start: side,
    end: side,
    bottom: Math.max(insets.bottom - 8, 12),
    height: BAR.height,
    paddingTop: labelsBelow ? 5 : 0,
    paddingBottom: 0,
    paddingHorizontal: 8,
    borderTopWidth: 0,
    backgroundColor: 'transparent',
  };
}

/** How much of the page's end the glass bar covers. */
export function useBarSpace(): number {
  const bar = useGlassBar();
  return bar ? Number(bar.bottom) + BAR.height : 0;
}

export function BarGlass() {
  return <Surface style={[StyleSheet.absoluteFill, { borderRadius: BAR.height / 2 }]} />;
}

const styles = StyleSheet.create({
  // Glass has a shadow and an edge of its own.
  glass: { shadowOpacity: 0 },
});
