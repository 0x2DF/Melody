/**
 * The skins the user can choose between (SDS §4.1). A skin's tokens are in
 * `styles/skins.css` and its icon in `assets/skins`. The core keeps the same ids.
 */
export const SKINS = [
  { id: 'classic', name: 'Classic', hint: 'Near-black panels and a single green.' },
  { id: 'neon', name: 'Neon Grid', hint: 'Synthwave magenta over a violet horizon.' },
  { id: 'liner', name: 'Liner Notes', hint: 'Cream record sleeves, ink and burnt orange.' },
  { id: 'concrete', name: 'Concrete', hint: 'Hard edges, thick rules and offset shadows.' },
  { id: 'phosphor', name: 'Phosphor', hint: 'A green-screen terminal with scanlines.' },
  { id: 'tidepool', name: 'Tidepool', hint: 'Deep sea teal, rounded like sea glass.' },
  { id: 'bubblegum', name: 'Bubblegum', hint: 'Candy pink and very round.' },
  { id: 'walnut', name: 'Walnut Hi-Fi', hint: 'Wood cabinet, brass dials.' },
  { id: 'blueprint', name: 'Blueprint', hint: 'Drafting paper, white lines, dashed edges.' },
  { id: 'riso', name: 'Risograph', hint: 'Two-ink print in pink and blue.' },
  { id: 'aurora', name: 'Aurora', hint: 'Northern lights behind glassy panels.' },
  { id: 'deco', name: 'Gilded Deco', hint: 'Black lacquer and gold, 1920s lettering.' },
] as const

export type SkinId = (typeof SKINS)[number]['id']

const icons = import.meta.glob<string>('./assets/skins/*.svg', {
  eager: true,
  query: '?url',
  import: 'default',
})

export const skinIcon = (id: SkinId) => icons[`./assets/skins/${id}.svg`]

const CACHE = 'melody.skin'

/** Re-skins the whole window. */
export function applySkin(id: string) {
  document.documentElement.dataset.skin = id
  // Only so the next start paints in this skin before the settings arrive.
  localStorage.setItem(CACHE, id)
}

export const applyCachedSkin = () => applySkin(localStorage.getItem(CACHE) ?? 'classic')
