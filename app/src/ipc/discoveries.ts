import type { Discovery } from './generated/Discovery'
import type { DiscoveryChange } from './generated/DiscoveryChange'
import type { DiscoveryImport } from './generated/DiscoveryImport'
import type { DiscoveryPage } from './generated/DiscoveryPage'
import type { DiscoveryStatus } from './generated/DiscoveryStatus'
import type { DiscoveryVideo } from './generated/DiscoveryVideo'
import { transport } from './transport'

export type { Discovery, DiscoveryChange, DiscoveryImport, DiscoveryStatus, DiscoveryVideo }

const invoke = <T = void>(command: string, args?: Record<string, unknown>) =>
  transport().invoke<T>(command, args)

/** Every discovery of the signed-in user, newest first. */
export const discoveriesList = () => invoke<Discovery[]>('discoveries_list')
export const discoveryAdd = (song: DiscoveryChange) => invoke<Discovery>('discovery_add', { song })
/** An empty text clears its field. */
export const discoveryUpdate = (id: string, change: DiscoveryChange) =>
  invoke<Discovery>('discovery_update', { id, change })
export const discoveryDelete = (id: string) => invoke('discovery_delete', { id })
/** Searches YouTube. The first result becomes the video of a song without one. */
export const discoveryVideos = (id: string) => invoke<DiscoveryVideo[]>('discovery_videos', { id })
/** Opens a page about the song in the browser. */
export const discoveryOpen = (id: string, page: DiscoveryPage) =>
  invoke('discovery_open', { id, page })
export const discoveriesSync = () => invoke('discoveries_sync')
/** How many songs have changes that signing out would lose. */
export const discoveriesUnsent = () => invoke<number>('discoveries_unsent')
/** Opens the system file dialog. `null` when the user cancels. */
export const discoveriesImport = () => invoke<DiscoveryImport | null>('discoveries_import')
/** Opens the system save dialog. `null` when the user cancels. */
export const discoveriesExport = () => invoke<string | null>('discoveries_export')
