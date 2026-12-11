import type { Album, Artist, FolderListing, ScanFolder, ScanReportEntry, Track } from './library'
import type { PlayerState, QueueState } from './player'
import type { Settings } from './settings'
import type { Transport } from './transport'

export const defaultSettings: Settings = {
  'playback.queueBehaviour': 'replace',
  'playback.gapless': true,
  'playback.replayGain': false,
  'recommendations.enabled': true,
  'ui.sidebarCollapsed': false,
}

export const mockTrack = (id: string, overrides: Partial<Track> = {}): Track => ({
  id,
  origin: 'library',
  title: `Track ${id}`,
  artist: 'Artist',
  album: 'Album',
  albumId: 'album',
  artistId: 'artist',
  genres: [],
  durationMs: 65_000,
  trackKey: id,
  availability: 'available',
  ...overrides,
})

export const mockFolder = (id: string, overrides: Partial<ScanFolder> = {}): ScanFolder => ({
  id,
  path: `C:\\Music\\${id}`,
  displayName: id,
  reachable: true,
  lastScanAt: 1,
  trackCount: 1,
  ...overrides,
})

export const mockPlayer = (overrides: Partial<PlayerState> = {}): PlayerState => ({
  status: 'stopped',
  positionMs: 0,
  volume: 1,
  muted: false,
  shuffle: false,
  repeat: 'off',
  ...overrides,
})

export interface MockLibrary {
  player: PlayerState
  queue: QueueState
  /** Makes the core refuse to reorder. */
  refuseMoves: boolean
  folders: ScanFolder[]
  tracks: Track[]
  albums: Album[]
  artists: Artist[]
  listings: Record<string, FolderListing>
  report: ScanReportEntry[]
  /** What the folder picker returns next; `null` is a cancelled dialog. */
  picked: ScanFolder | null
}

/** An in-memory core for UI tests. */
export function createMockTransport(initial: Partial<MockLibrary> = {}) {
  let settings = { ...defaultSettings }
  const library: MockLibrary = {
    player: mockPlayer(),
    queue: { entries: [], currentIndex: 0, shuffle: false, repeat: 'off', mode: 'queue' },
    refuseMoves: false,
    folders: [],
    tracks: [],
    albums: [],
    artists: [],
    listings: {},
    report: [],
    picked: null,
    ...initial,
  }
  const listeners = new Map<string, Set<(payload: never) => void>>()
  const calls: { command: string; args?: Record<string, unknown> }[] = []

  const emit = (event: string, payload: unknown) =>
    listeners.get(event)?.forEach((handler) => handler(payload as never))

  const changed = (next: Settings) => {
    settings = next
    emit('settings:changed', settings)
    return settings
  }

  const matching = (text: string) =>
    library.tracks.filter((track) => track.title.toLowerCase().includes(text.toLowerCase()))

  const handlers: Record<string, (args: Record<string, never>) => unknown> = {
    settings_get: () => settings,
    settings_set: ({ key, value }) => changed({ ...settings, [key]: value }),
    settings_reset: () => changed({ ...defaultSettings }),
    folders_list: () => library.folders,
    folders_add: () => {
      const { picked } = library
      if (picked) {
        library.folders = [...library.folders, picked]
        emit('library:changed', null)
      }
      return picked
    },
    folders_remove: ({ id }) => {
      library.folders = library.folders.filter((folder) => folder.id !== id)
      emit('library:changed', null)
    },
    scan_start: () => undefined,
    scan_report: () => library.report,
    library_tracks: ({ query }) => {
      const { filter = '', offset = 0, limit = 1000 } = query as Record<string, never>
      const found = matching(filter)
      return { items: found.slice(offset, offset + limit), total: found.length }
    },
    library_albums: () => library.albums,
    library_artists: () => library.artists,
    library_folder: ({ folderId, path }) =>
      library.listings[`${folderId}/${path}`] ?? { folderId, path, folders: [], tracks: [] },
    search: ({ query }) => ({ library: matching(query) }),
    player_get: () => library.player,
    queue_get: () => library.queue,
    queue_move: () => {
      if (library.refuseMoves) {
        throw { code: 'QUEUE_ENTRY_NOT_FOUND', message: 'Could not reorder.', retryable: false }
      }
    },
    // The player itself is the core's; tests check what it is asked to do.
    ...Object.fromEntries(
      [
        'toggle',
        'next',
        'previous',
        'seek',
        'set_volume',
        'set_muted',
        'set_repeat',
        'set_shuffle',
        'queue_play',
        'queue_add',
        'queue_play_next',
        'queue_play_entry',
        'queue_remove',
        'queue_clear',
      ].map((command) => [command, () => undefined]),
    ),
  }

  const transport: Transport = {
    async invoke<T>(command: string, args?: Record<string, unknown>) {
      calls.push({ command, args })
      const handler = handlers[command]
      if (!handler) throw new Error(`unmocked command: ${command}`)
      return handler((args ?? {}) as Record<string, never>) as T
    },
    async listen<T>(event: string, handler: (payload: T) => void) {
      const set = listeners.get(event) ?? new Set()
      listeners.set(event, set.add(handler as (payload: never) => void))
      return () => {
        set.delete(handler as (payload: never) => void)
      }
    },
    fileSrc: (path, scheme) => `${scheme}://${path}`,
  }

  return { transport, calls, emit, library }
}
