import { useEffect } from 'react'
import { applySkin } from '../skins'
import { useSettings } from '../useSettings'
import { applyWindowLook } from '../windowLook'

/** Wears the chosen skin, title bar and transparency, once the settings have said which. */
export function useSkin() {
  const settings = useSettings().data
  const skin = settings?.['ui.skin']
  const titleBar = settings?.['ui.titleBar']
  const transparency = settings?.['ui.transparency']
  useEffect(() => {
    if (skin) applySkin(skin)
  }, [skin])
  useEffect(() => {
    if (titleBar && transparency) applyWindowLook(titleBar, transparency)
  }, [titleBar, transparency])
}
