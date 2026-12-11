import { create } from 'zustand'
import type { ScanProgress } from '../ipc/library'

/** Mirrors the scan the core is running, if any. */
export const useScanStore = create<{ progress: ScanProgress | null }>()(() => ({
  progress: null,
}))
