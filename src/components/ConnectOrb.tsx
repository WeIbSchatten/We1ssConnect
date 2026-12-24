import { Ionicons } from '@expo/vector-icons';
import { useEffect, useState } from 'react';
import { AccessibilityInfo, Animated, Easing, Platform, Pressable, StyleSheet, View } from 'react-native';
import Svg, { Circle } from 'react-native-svg';

import { orbitSeconds, PLANETS, planetSeconds } from '@/lib/motion';
import { usePalette } from '@/lib/theme';

export type OrbState = 'off' | 'connecting' | 'on' | 'error';

const SIZE = 236;
const DISC = 156;
const ORBIT = 206;
const native = Platform.OS !== 'web';

function useReducedMotion(): boolean {
  const [reduced, setReduced] = useState(false);
  useEffect(() => {
    AccessibilityInfo.isReduceMotionEnabled().then(setReduced, () => undefined);
    const sub = AccessibilityInfo.addEventListener('reduceMotionChanged', setReduced);
    return () => sub.remove();
  }, []);
  return reduced;
}

function useLoop(active: boolean, duration: number, easing = Easing.linear) {
  const [v] = useState(() => new Animated.Value(0));
  useEffect(() => {
    if (!active) {
      v.stopAnimation();
      v.setValue(0);
      return;
    }
    const loop = Animated.loop(Animated.timing(v, { toValue: 1, duration, easing, useNativeDriver: native }));
    loop.start();
    return () => loop.stop();
  }, [active, duration, easing, v]);
  return v;
}

/**
 * The connect button, in the colour of the theme: an outline while off, filled once connected, red
 * after a failure. Its motion carries the state too: still rings while off, a sweeping arc
 * while connecting, and once connected a slow breath with planets on their own orbits, each at
 * its own pace like real ones, all quicker with the traffic through the tunnel.
 */
export function ConnectOrb({
  state,
  speed,
  disabled,
  onPress,
  label,
}: {
  state: OrbState;
  /** Bytes per second through the tunnel, down plus up. */
  speed: number;
  disabled?: boolean;
  onPress: () => void;
  label: string;
}) {
  const p = usePalette();
  const reduced = useReducedMotion();
  const on = state === 'on';
  const connecting = state === 'connecting';
  const color = state === 'error' ? p.error : p.accent;

  const [press] = useState(() => new Animated.Value(1));
  const [lit] = useState(() => new Animated.Value(on ? 1 : 0));
  useEffect(() => {
    Animated.timing(lit, { toValue: on ? 1 : 0, duration: 520, easing: Easing.out(Easing.cubic), useNativeDriver: native }).start();
  }, [on, lit]);

  const sweep = useLoop(connecting && !reduced, 1100);
  const breath = useLoop(on && !reduced, 3200, Easing.inOut(Easing.sin));
  // Re-keyed by speed bucket, so the orbit only restarts when the pace really changes.
  const seconds = Math.round(orbitSeconds(speed) * 2) / 2;
  const periods = planetSeconds(seconds);
  const orbits = [
    useLoop(on && !reduced, periods[0] * 1000),
    useLoop(on && !reduced, periods[1] * 1000),
    useLoop(on && !reduced, periods[2] * 1000),
  ];

  const spin = (v: Animated.Value) => v.interpolate({ inputRange: [0, 1], outputRange: ['0deg', '360deg'] });
  const halo = breath.interpolate({ inputRange: [0, 0.5, 1], outputRange: [0.14, 0.3, 0.14] });
  const haloScale = breath.interpolate({ inputRange: [0, 0.5, 1], outputRange: [1, 1.06, 1] });

  return (
    <View style={styles.wrap}>
      {/* Halo: fades in on connect, then breathes. */}
      <Animated.View
        pointerEvents="none"
        style={[
          styles.halo,
          { backgroundColor: p.accent, opacity: Animated.multiply(lit, halo), transform: [{ scale: haloScale }] },
        ]}
      />
      <Svg pointerEvents="none" width={SIZE} height={SIZE} style={StyleSheet.absoluteFill}>
        <Circle cx={SIZE / 2} cy={SIZE / 2} r={ORBIT / 2} stroke={color} strokeOpacity={0.22} strokeWidth={1} fill="none" />
        <Circle cx={SIZE / 2} cy={SIZE / 2} r={DISC / 2 + 14} stroke={color} strokeOpacity={0.12} strokeWidth={1} fill="none" />
        {on && <Circle cx={SIZE / 2} cy={SIZE / 2} r={PLANETS[2].radius} stroke={color} strokeOpacity={0.08} strokeWidth={1} fill="none" />}
      </Svg>
      {connecting && (
        <Animated.View pointerEvents="none" style={[StyleSheet.absoluteFill, { transform: [{ rotate: spin(sweep) }] }]}>
          <Svg width={SIZE} height={SIZE}>
            <Circle
              cx={SIZE / 2}
              cy={SIZE / 2}
              r={ORBIT / 2}
              stroke={color}
              strokeWidth={3}
              strokeLinecap="round"
              strokeDasharray={`${(Math.PI * ORBIT) / 5} ${Math.PI * ORBIT}`}
              fill="none"
            />
          </Svg>
        </Animated.View>
      )}
      {on &&
        PLANETS.map((planet, i) => (
          <Animated.View
            key={planet.radius}
            pointerEvents="none"
            style={[StyleSheet.absoluteFill, { opacity: lit, transform: [{ rotate: spin(orbits[i]) }] }]}>
            <View
              style={[
                styles.satellite,
                {
                  width: planet.size,
                  height: planet.size,
                  borderRadius: planet.size / 2,
                  top: SIZE / 2 - planet.size / 2,
                  left: SIZE / 2 - planet.size / 2,
                  backgroundColor: p.accent,
                  opacity: 1 - i * 0.22,
                  transform: [{ rotate: `${planet.phase}deg` }, { translateY: -planet.radius }],
                },
              ]}
            />
          </Animated.View>
        ))}
      <Animated.View style={{ transform: [{ scale: press }] }}>
        <Pressable
          onPress={onPress}
          disabled={disabled}
          accessibilityRole="button"
          accessibilityLabel={label}
          onPressIn={() => Animated.spring(press, { toValue: 0.94, useNativeDriver: native, speed: 40 }).start()}
          onPressOut={() => Animated.spring(press, { toValue: 1, useNativeDriver: native, friction: 4 }).start()}
          style={[
            styles.disc,
            { backgroundColor: on ? p.accent : p.surface, borderColor: color, opacity: disabled ? 0.45 : 1 },
          ]}>
          <Ionicons name="power" size={58} color={on ? p.onAccent : color} />
        </Pressable>
      </Animated.View>
    </View>
  );
}

const styles = StyleSheet.create({
  wrap: { width: SIZE, height: SIZE, alignItems: 'center', justifyContent: 'center' },
  halo: { position: 'absolute', width: DISC + 40, height: DISC + 40, borderRadius: (DISC + 40) / 2 },
  disc: {
    width: DISC,
    height: DISC,
    borderRadius: DISC / 2,
    borderWidth: 2,
    alignItems: 'center',
    justifyContent: 'center',
  },
  satellite: { position: 'absolute' },
});
