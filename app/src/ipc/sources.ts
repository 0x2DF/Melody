import type { ManifestSummary } from './generated/ManifestSummary'
import type { NewSource } from './generated/NewSource'
import type { Source } from './generated/Source'
import type { SourceAuth } from './generated/SourceAuth'
import type { SourceChange } from './generated/SourceChange'
import type { SourceKind } from './generated/SourceKind'
import type { SourceStatus } from './generated/SourceStatus'
import { transport } from './transport'

export type {
  ManifestSummary,
  NewSource,
  Source,
  SourceAuth,
  SourceChange,
  SourceKind,
  SourceStatus,
}
export type { ManifestProgress } from './generated/ManifestProgress'

export const sourcesList = () => transport().invoke<Source[]>('sources_list')
export const sourceAdd = (source: NewSource) => transport().invoke<Source>('source_add', { source })
export const sourceUpdate = (id: string, change: SourceChange) =>
  transport().invoke<Source>('source_update', { id, change })
export const sourceRemove = (id: string) => transport().invoke<void>('source_remove', { id })
export const sourceRefresh = (id: string) => transport().invoke<void>('source_refresh', { id })

/** The output folder is chosen in the system picker. `null` when the user cancels. */
export const manifestGenerate = (request: {
  folderId: string
  path: string
  baseUrl?: string
  artwork: boolean
}) => transport().invoke<ManifestSummary | null>('manifest_generate', request)
