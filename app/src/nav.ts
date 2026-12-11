import type { IconType } from 'react-icons'
import { HiHome } from 'react-icons/hi'
import { BiSearch } from 'react-icons/bi'
import { MdExplore, MdGroups, MdRadio } from 'react-icons/md'

export type Feature =
  | 'catalog_sources'
  | 'manifest_generation'
  | 'offline_cache'
  | 'explore'
  | 'online_lyrics'
  | 'recommendations'
  | 'radio'
  | 'jam'

export interface NavItem {
  id: string
  label: string
  icon: IconType
  route: string
  feature?: Feature
}

export const NAV: NavItem[] = [
  { id: 'home', label: 'Home', icon: HiHome, route: '/' },
  { id: 'search', label: 'Search', icon: BiSearch, route: '/search' },
  { id: 'explore', label: 'Explore', icon: MdExplore, route: '/explore', feature: 'explore' },
  { id: 'radio', label: 'Radio', icon: MdRadio, route: '/radio', feature: 'radio' },
  { id: 'jam', label: 'Jam', icon: MdGroups, route: '/jam', feature: 'jam' },
]
