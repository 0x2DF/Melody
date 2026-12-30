import type { AuthState, UserSession } from './auth'
import type { CacheRef, CacheStatus } from './cache'
import type { DataLocation } from './data'
import type { Discovery, DiscoveryChange, DiscoveryImport, DiscoveryVideo } from './discoveries'
import type { Album, Artist, FolderListing, ScanFolder, ScanReportEntry, Track } from './library'
import type { PlayerState, QueueState } from './player'
import type { Lyrics, Playlist, PlaylistItem } from './playlists'
import type { Settings } from './settings'
import type { NewSource, Source, SourceChange } from './sources'
import type { Transport } from './transport'

export const defaultSettings: Settings = {
  'playback.queueBehaviour': 'replace',
  'playback.gapless': true,
  'playback.replayGain': false,
  'recommendations.enabled': true,
  'ui.sidebarCollapsed': false,
  'ui.showQuality': true,
  'cache.location': '',
  'cache.limitBytes': 5 * 1024 ** 3,
  'cache.whileStreaming': true,
  'ui.skin': 'evergreen',
  'ui.titleBar': 'slim',
  'ui.transparency': 'off',
  'ui.miniPlayerPosition': '',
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
  codec: 'MP3',
  bitrateKbps: 320,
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

export const mockSource = (id: string, overrides: Partial<Source> = {}): Source => ({
  id,
  kind: 'manifest',
  name: `Source ${id}`,
  url: `https://example.test/${id}.json`,
  isPreset: false,
  enabled: true,
  status: 'online',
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

export const mockPlaylist = (id: string, overrides: Partial<Playlist> = {}): Playlist => ({
  id,
  kind: 'user',
  name: `Playlist ${id}`,
  entryCount: 0,
  durationMs: 0,
  createdAt: 1,
  updatedAt: 1,
  ...overrides,
})

export const mockItem = (track: Track, id = `entry-${track.id}`): PlaylistItem => ({
  id,
  track,
  addedBy: 'user',
  addedAt: 1,
})

export const mockDiscovery = (id: string, overrides: Partial<Discovery> = {}): Discovery => ({
  id,
  title: `Song ${id}`,
  artist: 'Artist',
  status: 'to_listen',
  favorite: false,
  addedVia: 'user',
  createdAt: 1,
  ...overrides,
})

export const mockUser = (overrides: Partial<UserSession> = {}): UserSession => ({
  userId: 'user-1',
  email: 'ada@example.test',
  displayName: 'Ada',
  tier: 'registered',
  ...overrides,
})

/** Signed out, or signed in as `user`, with every feature needing an account. */
export const mockAuth = (user?: UserSession, overrides: Partial<AuthState> = {}): AuthState => ({
  configured: true,
  user,
  tier: user?.tier ?? 'unregistered',
  gates: (
    [
      'catalog_sources',
      'manifest_generation',
      'offline_cache',
      'explore',
      'online_lyrics',
      'recommendations',
      'radio',
      'jam',
      'discoveries',
    ] as const
  ).map((feature) => ({ feature, minTier: 'registered' })),
  reachable: true,
  sessionEnded: false,
  ...overrides,
})

export interface MockLibrary {
  auth: AuthState
  player: PlayerState
  queue: QueueState
  /** Makes the core refuse to reorder. */
  refuseMoves: boolean
  folders: ScanFolder[]
  tracks: Track[]
  albums: Album[]
  artists: Artist[]
  recentAlbums: Album[]
  recentPlays: Track[]
  listings: Record<string, FolderListing>
  report: ScanReportEntry[]
  /** Favorites and 100 Most Played come first, as the core lists them. */
  playlists: Playlist[]
  /** The entries of each playlist, by playlist id. */
  entries: Record<string, PlaylistItem[]>
  /** Lyrics by track id; a track without any has none. */
  lyrics: Record<string, Lyrics>
  /** What the file dialogs of playlist import and export return next. */
  imported: { playlist: Playlist; imported: number; unavailable: number } | null
  /** What the folder picker returns next; `null` is a cancelled dialog. */
  picked: ScanFolder | null
  sources: Source[]
  presets: Source[]
  /** The albums listed on Home from catalog sources. */
  sourceAlbums: Album[]
  /** The sources Explore reports as out of reach. */
  unreachable: string[]
  pinned: CacheRef[]
  dataLocation: DataLocation
  discoveries: Discovery[]
  /** What a video search finds; `null` makes it fail. */
  videos: DiscoveryVideo[] | null
  unsent: number
  /** What importing songs returns next; `null` is a cancelled dialog. */
  importedSongs: DiscoveryImport | null
}

/** An in-memory core for UI tests. */
export function createMockTransport(initial: Partial<MockLibrary> = {}) {
  let settings = { ...defaultSettings }
  const library: MockLibrary = {
    auth: mockAuth(),
    player: mockPlayer(),
    queue: { entries: [], currentIndex: 0, shuffle: false, repeat: 'off', mode: 'queue' },
    refuseMoves: false,
    folders: [],
    tracks: [],
    albums: [],
    artists: [],
    recentAlbums: [],
    recentPlays: [],
    listings: {},
    report: [],
    playlists: [
      mockPlaylist('favorites', { kind: 'favorites', name: 'Favorites' }),
      mockPlaylist('most_played', { kind: 'most_played', name: '100 Most Played' }),
    ],
    entries: {},
    lyrics: {},
    imported: null,
    picked: null,
    sources: [],
    presets: [],
    sourceAlbums: [],
    unreachable: [],
    pinned: [],
    dataLocation: { path: 'C:/Melody/data' },
    discoveries: [],
    videos: [],
    unsent: 0,
    importedSongs: null,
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

  const setAuth = (auth: AuthState) => {
    library.auth = auth
    emit('auth:changed', auth)
  }
  const signIn = (email: string) => setAuth(mockAuth(mockUser({ email })))

  const matching = (text: string) =>
    library.tracks.filter((track) => track.title.toLowerCase().includes(text.toLowerCase()))

  let nextId = 1
  const entriesOf = (id: string) => (library.entries[id] ??= [])
  const playlist = (id: string) => {
    const found = library.playlists.find((candidate) => candidate.id === id)
    if (!found) throw { code: 'PLAYLIST_NOT_FOUND', message: 'No such playlist.', retryable: false }
    return found
  }
  /** Keeps the totals the core keeps and tells the UI, as the core does. */
  const touch = (id: string) => {
    const list = playlist(id)
    const items = entriesOf(id)
    list.entryCount = items.length
    list.durationMs = items.reduce((sum, item) => sum + (item.track.durationMs ?? 0), 0)
    emit('playlists:changed', null)
  }
  const tracksOf = (scope: Record<string, unknown>) =>
    scope.kind === 'tracks'
      ? (scope.ids as string[]).flatMap((id) => library.tracks.filter((track) => track.id === id))
      : library.tracks

  const cache = (): CacheStatus => ({
    location: settings['cache.location'] || 'C:\\Melody\\cache',
    limitBytes: settings['cache.limitBytes'],
    usedBytes: 0,
    cacheWhileStreaming: settings['cache.whileStreaming'],
    pinned: library.pinned,
    overLimit: 0,
  })
  const same = (a: CacheRef, b: CacheRef) => a.kind === b.kind && a.id === b.id
  const pin = (pinned: CacheRef[]) => {
    library.pinned = pinned
    emit('cache:changed', null)
  }

  const changeDiscovery = (song: Discovery, change: DiscoveryChange) => {
    const { video, ...rest } = change
    Object.assign(song, rest, video === undefined ? {} : { videoId: video })
    emit('discoveries:changed', null)
    return { ...song }
  }
  const discovery = (id: string) => library.discoveries.find((song) => song.id === id)!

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
    library_recent_albums: () => library.recentAlbums,
    history_recent: () => library.recentPlays,
    library_folder: ({ folderId, path }) =>
      library.listings[`${folderId}/${path}`] ?? { folderId, path, folders: [], tracks: [] },
    search: ({ query, scopes }) => ({
      library: matching(query).filter((track) => track.origin === 'library'),
      catalog: matching(query).filter((track) => track.origin === 'catalog'),
      remote: (scopes as string[]).includes('preset')
        ? library.presets.map(({ id, name }) => ({ sourceId: id, name, origin: 'preset' }))
        : [],
    }),
    presets_list: () => library.presets.map((preset) => ({ ...preset })),
    preset_toggle: ({ id, enabled }) => {
      library.presets.find((preset) => preset.id === id)!.enabled = enabled as boolean
    },
    explore_new: () => library.tracks.filter((track) => track.origin === 'catalog'),
    explore_popular: () => ({
      tracks: library.tracks.filter((track) => track.origin === 'preset'),
      unreachable: library.unreachable,
    }),
    explore_genres: () => ['jazz', 'rock'],
    explore_genre: () => ({ tracks: library.tracks, unreachable: library.unreachable }),
    sources_recent_albums: () => library.sourceAlbums,
    track_reveal: () => undefined,
    // One silent column: 48 kHz, stereo, a minute long.
    spectrogram_get: () => {
      const bytes = new ArrayBuffer(12 + 1025)
      const header = new DataView(bytes)
      ;[48_000, 2, 60_000].forEach((value, i) => header.setUint32(i * 4, value, true))
      return bytes
    },
    spectrogram_cancel: () => undefined,
    mini_player_open: () => undefined,
    mini_player_close: () => undefined,
    player_get: () => library.player,
    queue_get: () => library.queue,
    queue_move: () => {
      if (library.refuseMoves) {
        throw { code: 'QUEUE_ENTRY_NOT_FOUND', message: 'Could not reorder.', retryable: false }
      }
    },
    playlists_list: () => library.playlists.map((list) => ({ ...list })),
    // Copies, as data from the core is never shared with the cache.
    playlist_get: ({ id }) => ({ playlist: { ...playlist(id) }, items: [...entriesOf(id)] }),
    playlist_create: ({ name, description }) => {
      const created = mockPlaylist(`p${nextId++}`, { name, description })
      library.playlists = [...library.playlists, created]
      emit('playlists:changed', null)
      return created
    },
    playlist_update: ({ id, name, description }) => {
      const list = playlist(id)
      if (name !== undefined) list.name = name
      if (description !== undefined) list.description = description || undefined
      emit('playlists:changed', null)
      return list
    },
    playlist_delete: ({ id }) => {
      library.playlists = library.playlists.filter((list) => list.id !== id)
      emit('playlists:changed', null)
    },
    playlist_matches: ({ scope }) => {
      const asked = tracksOf(scope as Record<string, unknown>)
      const playlists = library.playlists
        .filter((list) => list.kind === 'user')
        .map((list) => {
          const held = new Set(entriesOf(list.id).map((item) => item.track.id))
          return { id: list.id, count: asked.filter((track) => held.has(track.id)).length }
        })
        .filter((match) => match.count > 0)
      return { total: asked.length, playlists }
    },
    playlist_add: ({ id, scope, skipHeld }) => {
      const held = new Set(entriesOf(id).map((item) => item.track.id))
      const added = tracksOf(scope as Record<string, unknown>).filter(
        (track) => !skipHeld || !held.has(track.id),
      )
      entriesOf(id).push(...added.map((track) => mockItem(track, `entry-${nextId++}`)))
      touch(id)
      return added.length
    },
    playlist_remove: ({ id, entryIds }) => {
      library.entries[id] = entriesOf(id).filter(
        (item) => !(entryIds as string[]).includes(item.id),
      )
      touch(id)
    },
    playlist_move: ({ id, entryId, toIndex }) => {
      if (library.refuseMoves) {
        throw { code: 'PLAYLIST_ENTRY_NOT_FOUND', message: 'Could not reorder.', retryable: false }
      }
      const items = entriesOf(id)
      const from = items.findIndex((item) => item.id === entryId)
      items.splice(toIndex as number, 0, ...items.splice(from, 1))
      emit('playlists:changed', null)
    },
    favorite_toggle: ({ trackId }) => {
      const items = entriesOf('favorites')
      const at = items.findIndex((item) => item.track.id === trackId)
      const track = library.tracks.find((candidate) => candidate.id === trackId)
      if (at >= 0) items.splice(at, 1)
      else if (track) items.push(mockItem(track, `fav-${trackId}`))
      touch('favorites')
      return at < 0
    },
    playlist_export: ({ id }) => ({ name: `${playlist(id).name}.m3u8`, saved: 1, skipped: 0 }),
    playlist_import: () => library.imported,
    queue_save_as_playlist: ({ name }) => {
      const created = mockPlaylist(`p${nextId++}`, { name })
      library.playlists = [...library.playlists, created]
      emit('playlists:changed', null)
      return created
    },
    sources_list: () => library.sources.map((source) => ({ ...source })),
    source_add: ({ source }) => {
      const { kind, name, url } = source as NewSource
      const added = mockSource(`s${nextId++}`, { kind, url, name: name ?? url, trackCount: 0 })
      library.sources = [...library.sources, added]
      return added
    },
    source_update: ({ id, change }) => {
      const found = library.sources.find((source) => source.id === id)!
      const { name, url } = change as SourceChange
      Object.assign(found, { name: name ?? found.name, url: url ?? found.url })
      return { ...found }
    },
    source_remove: ({ id }) => {
      library.sources = library.sources.filter((source) => source.id !== id)
    },
    source_refresh: () => undefined,
    discoveries_list: () => library.discoveries.map((song) => ({ ...song })),
    discovery_add: ({ song }) => {
      const added = mockDiscovery(`d${nextId++}`, { title: '', artist: '' })
      library.discoveries = [added, ...library.discoveries]
      return changeDiscovery(added, song)
    },
    discovery_update: ({ id, change }) => changeDiscovery(discovery(id), change),
    discovery_delete: ({ id }) => {
      library.discoveries = library.discoveries.filter((song) => song.id !== id)
      emit('discoveries:changed', null)
    },
    discovery_videos: ({ id }) => {
      if (!library.videos) {
        throw { code: 'VIDEO_SEARCH_FAILED', message: 'YouTube failed.', retryable: true }
      }
      const song = discovery(id)
      const first = library.videos[0]
      if (first && !song.videoId) changeDiscovery(song, { video: first.videoId })
      return library.videos
    },
    discovery_open: () => undefined,
    discoveries_sync: () => undefined,
    discoveries_unsent: () => library.unsent,
    discoveries_import: () => library.importedSongs,
    discoveries_export: () => 'Discoveries.json',
    manifest_generate: () => ({ tracks: 2, parts: 1 }),
    cache_status: cache,
    cache_pin: ({ refs }) => pin([...library.pinned, ...(refs as CacheRef[])]),
    cache_unpin: ({ refs }) =>
      pin(library.pinned.filter((kept) => !(refs as CacheRef[]).some((ref) => same(ref, kept)))),
    cache_clear: () => pin([]),
    cache_set_location: () => cache(),
    data_location_get: () => library.dataLocation,
    lyrics_get: ({ trackId }) => library.lyrics[trackId] ?? { kind: 'none' },
    auth_state: () => library.auth,
    auth_sign_up: () => 'confirmEmail',
    auth_sign_in_password: ({ email, password }) => {
      if (password === 'wrong') {
        throw { code: 'AUTH_REJECTED', message: 'Invalid login credentials', retryable: false }
      }
      signIn(email)
    },
    auth_sign_in_magic_link: () => undefined,
    auth_sign_in_google: () => undefined,
    auth_sign_out: () => setAuth(mockAuth()),
    account_update: ({ displayName }) =>
      setAuth({ ...library.auth, user: { ...library.auth.user!, displayName } }),
    account_set_avatar: () => undefined,
    account_delete: () => setAuth(mockAuth()),
    // The player itself is the core's; tests check what it is asked to do.
    ...Object.fromEntries(
      [
        'pause',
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
