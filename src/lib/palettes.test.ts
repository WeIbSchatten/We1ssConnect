import { PALETTES } from './palettes';

/** WCAG contrast of two "#rrggbb" colours, 1 to 21. */
function contrast(a: string, b: string): number {
  const light = (color: string) => {
    const [r, g, bl] = [1, 3, 5]
      .map((at) => parseInt(color.slice(at, at + 2), 16) / 255)
      .map((v) => (v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * bl;
  };
  const [x, y] = [light(a), light(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
}

// 4.5 is WCAG's floor for text; 3.5 for the bold words and big signs on an accent button.
test.each(Object.entries(PALETTES).flatMap(([name, modes]) => Object.entries(modes).map(([mode, p]) => [`${name} ${mode}`, p] as const)))(
  '%s stays readable',
  (_, p) => {
    const poor = [
      ['text3 on a card', contrast(p.text3, p.surface), 4.5],
      ['text2 on a button', contrast(p.text2, p.surface2), 4.5],
      ['accent on a card', contrast(p.accent, p.surface), 4.5],
      ['error on a card', contrast(p.error, p.surface), 4.5],
      ['warning on a card', contrast(p.warning, p.surface), 4.5],
      ['success on a card', contrast(p.success, p.surface), 4.5],
      ['words on the accent', contrast(p.onAccent, p.accent), 3.5],
    ].filter(([, got, floor]) => got < floor);
    expect(poor).toEqual([]);
  },
);
