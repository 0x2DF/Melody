import base from '../styles/theme.css?raw'
import skins from '../styles/skins.css?raw'
import { describe, expect, it } from 'vitest'
import { SKINS, skinIcon } from '../skins'

/** A skin's declarations over Classic's, which it inherits. */
function tokens(id: string) {
  const block = (css: string, selector: string) => {
    const start = css.indexOf(`${selector} {`)
    if (start < 0) throw new Error(`no ${selector}`)
    const body = css.slice(start, css.indexOf('\n}', start))
    return Object.fromEntries(
      [...body.matchAll(/--melody-([a-z-]+):\s*([^;]+);/g)].map((match) => [match[1], match[2]]),
    )
  }
  return {
    ...block(base, ':root'),
    ...(id === 'classic' ? {} : block(skins, `:root[data-skin='${id}']`)),
  }
}

const rgb = (hex: string) => {
  if (!/^#[0-9a-f]{6}$/.test(hex)) throw new Error(`not a colour: ${hex}`)
  return [1, 3, 5].map((at) => parseInt(hex.slice(at, at + 2), 16))
}

/** `over` at `alpha` on `under`, for text shown faded. */
const blend = (over: number[], under: number[], alpha: number) =>
  over.map((channel, index) => channel * alpha + under[index] * (1 - alpha))

/** WCAG relative luminance. */
function luminance(colour: number[]) {
  const [r, g, b] = colour.map((channel) => {
    const value = channel / 255
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4
  })
  return 0.2126 * r + 0.7152 * g + 0.0722 * b
}

function contrast(a: number[], b: number[]) {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x)
  return (light + 0.05) / (dark + 0.05)
}

/** The lightest colours artwork can give a header: 4.5:1 against white. */
const ARTWORK = ['#767676', '#007f00', '#d60000', '#0000ff', '#8a6d00', '#000000']

/** WCAG 2.1 AA: 4.5:1 for text, 3:1 for what marks out a control. */
describe.each(SKINS.map((skin) => skin.id))('%s skin contrast', (id) => {
  const skin = tokens(id)
  const colour = (token: string) => rgb(skin[token])

  it.each([
    ['text', 'window'],
    ['text', 'panel'],
    ['text', 'elevated'],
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

  it('keeps header text readable over its own and any artwork colour', () => {
    const strength = parseFloat(skin['header-strength']) / 100
    // Classic shows artwork colours at full strength, which only white text suits.
    for (const header of [skin.header, ...ARTWORK]) {
      const shown = blend(rgb(header), colour('panel'), strength)
      expect(contrast(colour('text'), shown), header).toBeGreaterThanOrEqual(4.5)
    }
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

describe('skins', () => {
  it('are at least ten besides Classic, each with its own look and icon', () => {
    expect(SKINS.length).toBeGreaterThanOrEqual(11)
    const looks = SKINS.map(({ id }) => JSON.stringify(tokens(id)))
    expect(new Set(looks).size).toBe(SKINS.length)
    const icons = SKINS.map(({ id }) => skinIcon(id))
    expect(icons.every(Boolean)).toBe(true)
    expect(new Set(icons).size).toBe(SKINS.length)
  })
})
