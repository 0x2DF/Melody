import { create } from 'zustand'

/** UI-only state. State owned by the core is mirrored in its own stores. */
interface UiState {
  modal: string | null
  openModal: (modal: string) => void
  closeModal: () => void
  /** The first-run screen: undecided until the folders are known. */
  welcome: 'undecided' | 'open' | 'closed'
  setWelcome: (welcome: 'open' | 'closed') => void
}

export const useUiStore = create<UiState>()((set) => ({
  modal: null,
  openModal: (modal) => set({ modal }),
  closeModal: () => set({ modal: null }),
  welcome: 'undecided',
  setWelcome: (welcome) => set({ welcome }),
}))
