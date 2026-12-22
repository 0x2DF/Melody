import { plural } from '../format'
import type { PlayScope } from '../ipc/player'
import { playlistAdd } from '../ipc/playlists'
import { showSuccess } from '../notify'

/** Adds to a playlist and says how many songs went in. */
export const addSongs = (
  playlist: { id: string; name: string },
  scope: PlayScope,
  skipHeld = false,
) =>
  playlistAdd(playlist.id, scope, skipHeld).then((count) =>
    showSuccess(`Added ${plural(count, 'song')} to “${playlist.name}”.`),
  )
