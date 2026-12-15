import { getCurrentWindow } from '@tauri-apps/api/window'
import { transport } from './transport'

// The window is asked for on each call, so a page outside Tauri only fails when
// a window button is pressed.
export const windowMinimize = async () => getCurrentWindow().minimize()

export const windowClose = async () => getCurrentWindow().close()

export const windowIsFullscreen = async () => getCurrentWindow().isFullscreen()

export const windowSetFullscreen = async (fullscreen: boolean) =>
  getCurrentWindow().setFullscreen(fullscreen)

/** Shows the mini player and puts the main window away. */
export const miniPlayerOpen = () => transport().invoke('mini_player_open')

/** Closes the mini player and brings the main window back. */
export const miniPlayerClose = () => transport().invoke('mini_player_close')
