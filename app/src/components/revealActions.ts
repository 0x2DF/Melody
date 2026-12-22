import { trackReveal, type Track } from '../ipc/library'
import { showError } from '../notify'
import type { Action } from './ActionMenu'

/**
 * "Open in File Explorer", for a track that has a file on this device: a local
 * file, or the offline copy of a source's track.
 */
export const revealActions = (track: Track): Action[] =>
  track.availability === 'cached' ||
  (track.origin === 'library' && track.availability === 'available')
    ? [
        {
          label: 'Open in File Explorer',
          onSelect: () => void trackReveal(track.id).catch(showError),
        },
      ]
    : []
