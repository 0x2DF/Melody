import { BINS, type Spectrogram } from '../ipc/spectrogram'

export type Rgb = [number, number, number]
/** Colours along the scale, from the quietest (0) to full scale (1). */
export type Stops = [number, Rgb][]

/** The look of the usual spectrum analysers, whatever the skin. */
export const NORMAL_STOPS: Stops = [
  [0, [0, 0, 0]],
  [0.17, [20, 0, 90]],
  [0.33, [110, 0, 130]],
  [0.5, [205, 0, 80]],
  [0.62, [250, 20, 0]],
  [0.75, [255, 140, 0]],
  [0.88, [255, 235, 60]],
  [1, [255, 255, 255]],
]

/** `#rrggbb` or `#rgb`, the form skins give their colours in. */
export function parseHex(color: string, fallback: Rgb): Rgb {
  const digits = /^#([\da-f]{3}|[\da-f]{6})$/i.exec(color.trim())?.[1]
  if (!digits) return fallback
  const full = digits.length === 3 ? digits.replace(/./g, '$&$&') : digits
  return [0, 2, 4].map((at) => parseInt(full.slice(at, at + 2), 16)) as Rgb
}

const mix = (from: Rgb, to: Rgb, amount: number) =>
  from.map((value, i) => Math.round(value + (to[i] - value) * amount)) as Rgb

/**
 * From the panel's colour through the accent to the text's, so that louder
 * always stands out more, on a dark skin and a light one alike.
 */
export function themeStops(style: Pick<CSSStyleDeclaration, 'getPropertyValue'>): Stops {
  const token = (name: string, fallback: Rgb) =>
    parseHex(style.getPropertyValue(`--melody-${name}`), fallback)
  const panel = token('panel', [23, 23, 23])
  const accent = token('accent', [34, 197, 94])
  const text = token('text', [255, 255, 255])
  return [
    [0, panel],
    [0.35, mix(panel, accent, 0.3)],
    [0.65, accent],
    [1, text],
  ]
}

/** The colour of each of the 256 levels, three bytes apiece. */
export function palette(stops: Stops) {
  const colors = new Uint8ClampedArray(256 * 3)
  for (let level = 0; level < 256; level++) {
    const at = level / 255
    const next = Math.max(
      1,
      stops.findIndex(([position]) => position >= at),
    )
    const [start, from] = stops[next - 1]
    const [end, to] = stops[next]
    colors.set(mix(from, to, (at - start) / (end - start)), level * 3)
  }
  return colors
}

/** One pixel per column and frequency, the highest frequency at the top. */
export function pixels({ columns, levels }: Spectrogram, colors: Uint8ClampedArray) {
  const data = new Uint8ClampedArray(columns * BINS * 4)
  for (let x = 0; x < columns; x++) {
    for (let bin = 0; bin < BINS; bin++) {
      const color = levels[x * BINS + bin] * 3
      const at = ((BINS - 1 - bin) * columns + x) * 4
      data[at] = colors[color]
      data[at + 1] = colors[color + 1]
      data[at + 2] = colors[color + 2]
      data[at + 3] = 255
    }
  }
  return data
}
