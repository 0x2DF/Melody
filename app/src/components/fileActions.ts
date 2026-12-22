import { trackReveal, type Track } from '../ipc/library'
import { showError } from '../notify'
import { useUiStore } from '../stores/ui'
import type { Action } from './ActionMenu'

/**
 * What can be done with a track that has a file on this device: a local file,
 * or the offline copy of a source's track.
 */
export const fileActions = (track: Track): Action[] =>
  track.availability === 'cached' ||
  (track.origin === 'library' && track.availability === 'available')
    ? [
        {
          label: 'Open in File Explorer',
          onSelect: () => void trackReveal(track.id).catch(showError),
        },
        {
          label: 'View spectrogram',
          onSelect: () => useUiStore.getState().setSpectrogramTrack(track),
        },
      ]
    : []
