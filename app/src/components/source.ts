import type { Track } from '../ipc/library'

const SOURCES: Record<Track['origin'], string> = {
  library: 'Local file',
  catalog: 'Catalog source',
  preset: 'Preset source',
}

export const sourceName = (origin: Track['origin']) => SOURCES[origin]
