import { create } from 'zustand'

/** UI-only state. State owned by the core is mirrored in its own stores. */
interface UiState {
  modal: string | null
  openModal: (modal: string) => void
  closeModal: () => void
}

export const useUiStore = create<UiState>()((set) => ({
  modal: null,
  openModal: (modal) => set({ modal }),
  closeModal: () => set({ modal: null }),
}))
