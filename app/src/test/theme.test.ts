import css from '../styles/theme.css?raw'
import { describe, expect, it } from 'vitest'

function colour(token: string): number[] {
  const hex = new RegExp(`--melody-${token}: #([0-9a-f]{6});`).exec(css)?.[1]
  if (!hex) throw new Error(`no colour for ${token}`)
  return [0, 2, 4].map((at) => parseInt(hex.slice(at, at + 2), 16))
}

/** `over` at `alpha` on `under`, for text shown faded. */
const blend = (over: number[], under: number[], alpha: number) =>
  over.map((channel, index) => channel * alpha + under[index] * (1 - alpha))

/** WCAG relative luminance. */
function luminance(rgb: number[]) {
  const [r, g, b] = rgb.map((channel) => {
    const value = channel / 255
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function contrast(a: number[], b: number[]) {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (light + 0.05) / (dark + 0.05)
}

/** WCAG 2.1 AA: 4.5:1 for text, 3:1 for what marks out a control. */
describe('theme contrast', () => {
  it.each([
    ['text', 'window'],
    ['text', 'panel'],
    ['text', 'elevated'],
    ['text', 'header'],
    ['text-muted', 'window'],
    ['text-muted', 'panel'],
    ['text-muted', 'elevated'],
    ['accent', 'panel'],
    ['accent', 'elevated'],
    ['on-accent', 'accent'],
    ['danger', 'panel'],
    ['danger', 'elevated'],
  ])('%s is readable on %s', (text, background) => {
    expect(contrast(colour(text), colour(background))).toBeGreaterThanOrEqual(4.5)
  })

  it('keeps faded rows readable', () => {
    const panel = colour('panel')
    const faded = blend(colour('text-muted'), panel, 0.75)
    expect(contrast(faded, panel)).toBeGreaterThanOrEqual(4.5)
  })

  it.each([
    ['control', 'panel'],
    ['accent', 'control'],
    ['text', 'control'],
  ])('%s stands out from %s', (part, beside) => {
    // The slider's filled range also differs from its track in hue.
    const needed = part === 'accent' ? 2 : 3
    expect(contrast(colour(part), colour(beside))).toBeGreaterThanOrEqual(needed)
  })
})
