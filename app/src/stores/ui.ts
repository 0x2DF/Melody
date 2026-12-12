import { create } from 'zustand'
import type { PlayScope } from '../ipc/player'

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
}))
