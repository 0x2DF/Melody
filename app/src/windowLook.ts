/**
 * The window's title bar and transparency the user can choose between (SDS §4.1).
 * The looks are in `styles/theme.css`; the core keeps the same ids, and draws the
 * operating system's materials behind `mica` and `acrylic`.
 */
export const TITLE_BARS = [
  { id: 'slim', name: 'Slim', hint: 'A thin strip that stays out of the way.' },
  { id: 'glass', name: 'Glass', hint: 'A frosted bar with rounded buttons.' },
  { id: 'bold', name: 'Bold', hint: 'A solid bar in the skin’s accent colour.' },
  { id: 'system', name: 'System', hint: 'The standard Windows title bar.' },
] as const

export const TRANSPARENCIES = [
  { id: 'off', name: 'Off', hint: 'A solid window.' },
  { id: 'mica', name: 'Mica', hint: 'Tinted by your desktop wallpaper.' },
  { id: 'acrylic', name: 'Acrylic', hint: 'Frosted glass over what is behind.' },
  { id: 'glass', name: 'Glass', hint: 'See-through, with the windows behind shown softly.' },
  { id: 'clear', name: 'Clear', hint: 'Mostly see-through; only text and controls stay solid.' },
] as const

export type TitleBarId = (typeof TITLE_BARS)[number]['id']
export type TransparencyId = (typeof TRANSPARENCIES)[number]['id']

const CACHE = { titleBar: 'melody.titleBar', transparency: 'melody.transparency' }

const known = (list: readonly { id: string }[], id: string | null, fallback: string) =>
  list.some((item) => item.id === id) ? id! : fallback

/** Gives the page its title bar and transparency. */
export function applyWindowLook(titleBar: string, transparency: string) {
  const root = document.documentElement.dataset
  root.titleBar = titleBar
  root.transparency = transparency
  // Only so the next start paints in this look before the settings arrive.
  localStorage.setItem(CACHE.titleBar, titleBar)
  localStorage.setItem(CACHE.transparency, transparency)
}

export const applyCachedWindowLook = () =>
  applyWindowLook(
    known(TITLE_BARS, localStorage.getItem(CACHE.titleBar), 'slim'),
    known(TRANSPARENCIES, localStorage.getItem(CACHE.transparency), 'off'),
  )
