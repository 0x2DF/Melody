import type { IconType } from 'react-icons'
import { HiHome } from 'react-icons/hi'
import { BiSearch } from 'react-icons/bi'
import { MdExplore, MdGroups, MdPlaylistAdd, MdRadio } from 'react-icons/md'
import type { Feature } from './ipc/auth'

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
  {
    id: 'discoveries',
    label: 'Discoveries',
    icon: MdPlaylistAdd,
    route: '/discoveries',
    feature: 'discoveries',
  },
  { id: 'radio', label: 'Radio', icon: MdRadio, route: '/radio', feature: 'radio' },
  { id: 'jam', label: 'Jam', icon: MdGroups, route: '/jam', feature: 'jam' },
]
