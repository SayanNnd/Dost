// Colour sums: the shades of the cloth, and the words that read on a colour.
export const INK = '#1b1f3b'
export const CREAM = '#fffaf0'

const parts = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16))

/** `share` of the way from colour `a` to colour `b`. */
export function mix(a, b, share) {
  return '#' + parts(a).map((v, i) => Math.round(v + (parts(b)[i] - v) * share).toString(16).padStart(2, '0')).join('')
}

function light(hex) {
  const [r, g, b] = parts(hex).map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4))
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

/** The contrast of WCAG, from 1 to 21. */
export function contrast(a, b) {
  const [high, low] = [light(a), light(b)].sort((x, y) => y - x)
  return (high + 0.05) / (low + 0.05)
}

/** Ink or cream: the one that reads better on this colour. */
export const wordsOn = (colour) => (contrast(INK, colour) > contrast(CREAM, colour) ? INK : CREAM)
