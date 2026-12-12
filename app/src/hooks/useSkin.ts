import { useEffect } from 'react'
import { applySkin } from '../skins'
import { useSettings } from '../useSettings'

/** Wears the chosen skin, once the settings have said which it is. */
export function useSkin() {
  const skin = useSettings().data?.['ui.skin']
  useEffect(() => {
    if (skin) applySkin(skin)
  }, [skin])
}
