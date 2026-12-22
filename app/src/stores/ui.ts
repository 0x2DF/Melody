import { create } from 'zustand'
import type { Track } from '../ipc/library'
import type { PlayScope } from '../ipc/player'

export type SpectrogramView = 'normal' | 'theme'

export interface DuplicateAdd {
  playlist: { id: string; name: string }
  scope: PlayScope
  /** How many of the `total` songs the playlist holds already. */
  count: number
  total: number
}

/** What the "new playlist" dialog was opened for. */
export interface PlaylistDialog {
  /** Tracks to add to the new playlist. */
  scope?: PlayScope
  /** Save the queue instead of making an empty playlist. */
  fromQueue?: boolean
}

/** UI-only state. State owned by the core is mirrored in its own stores. */
interface UiState {
  modal: string | null
  openModal: (modal: string) => void
  closeModal: () => void
  /** The first-run screen: undecided until the folders are known. */
  welcome: 'undecided' | 'open' | 'closed'
  setWelcome: (welcome: 'open' | 'closed') => void
  /** The Current Queue View and the Detailed Track View. */
  queueOpen: boolean
  setQueueOpen: (open: boolean) => void
  detailsOpen: boolean
  setDetailsOpen: (open: boolean) => void
  signInOpen: boolean
  setSignInOpen: (open: boolean) => void
  playlistDialog: PlaylistDialog | null
  setPlaylistDialog: (dialog: PlaylistDialog | null) => void
  /** An add waiting to hear what to do about songs already there. */
  duplicateAdd: DuplicateAdd | null
  setDuplicateAdd: (add: DuplicateAdd | null) => void
  /** The track whose spectrogram is open. */
  spectrogramTrack: Track | null
  setSpectrogramTrack: (track: Track | null) => void
  /** Kept until the app closes. */
  spectrogramView: SpectrogramView
  setSpectrogramView: (view: SpectrogramView) => void
}

export const useUiStore = create<UiState>()((set) => ({
  modal: null,
  openModal: (modal) => set({ modal }),
  closeModal: () => set({ modal: null }),
  welcome: 'undecided',
  setWelcome: (welcome) => set({ welcome }),
  queueOpen: false,
  setQueueOpen: (queueOpen) => set({ queueOpen }),
  detailsOpen: false,
  setDetailsOpen: (detailsOpen) => set({ detailsOpen }),
  signInOpen: false,
  setSignInOpen: (signInOpen) => set({ signInOpen }),
  playlistDialog: null,
  setPlaylistDialog: (playlistDialog) => set({ playlistDialog }),
  duplicateAdd: null,
  setDuplicateAdd: (duplicateAdd) => set({ duplicateAdd }),
  spectrogramTrack: null,
  setSpectrogramTrack: (spectrogramTrack) => set({ spectrogramTrack }),
  spectrogramView: 'normal',
  setSpectrogramView: (spectrogramView) => set({ spectrogramView }),
}))
