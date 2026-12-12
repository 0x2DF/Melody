import { useState } from 'react'
import { useNavigate, useParams } from 'react-router'
import { Artwork } from '../components/Artwork'
import { ConfirmModal } from '../components/ConfirmModal'
import { Header } from '../components/Header'
import { useOfflineActions } from '../components/offline'
import { EditPlaylistModal } from '../components/PlaylistDialogs'
import { PlaylistTable } from '../components/PlaylistTable'
import { ScopeActions } from '../components/ScopeActions'
import { ViewState } from '../components/ViewState'
import { formatDuration, plural } from '../format'
import { toAppError } from '../ipc/errors'
import {
  playlistDelete,
  playlistExport,
  playlistRemove,
  type PlaylistFormat,
  type PlaylistItem,
} from '../ipc/playlists'
import { showError, showSuccess } from '../notify'
import { run } from '../run'
import { usePlaylist } from '../usePlaylists'

type Confirm = { kind: 'clear' } | { kind: 'delete' } | { kind: 'last'; item: PlaylistItem }

function exportAs(id: string, format: PlaylistFormat) {
  playlistExport(id, format)
    .then((result) => {
      if (!result) return
      const skipped = result.skipped
        ? ` ${plural(result.skipped, 'song')} without a file on this device were left out.`
        : ''
      showSuccess(`Saved ${plural(result.saved, 'song')} to “${result.name}”.${skipped}`)
    })
    .catch(showError)
}

export function PlaylistView() {
  const { id = '' } = useParams()
  const navigate = useNavigate()
  const offline = useOfflineActions()
  const query = usePlaylist(id)
  const detail = query.data
  const [editing, setEditing] = useState(false)
  const [confirm, setConfirm] = useState<Confirm | null>(null)

  if (!detail) {
    return (
      <>
        <Header title="Playlist" />
        {query.error && toAppError(query.error).code === 'PLAYLIST_NOT_FOUND' ? (
          <p className="text-muted px-6">This playlist no longer exists.</p>
        ) : (
          <ViewState error={query.error} onRetry={query.refetch} />
        )}
      </>
    )
  }

  const { playlist, items } = detail
  const user = playlist.kind === 'user'
  const editable = playlist.kind !== 'most_played'
  const scope = { kind: 'playlist', id } as const

  const remove = (item: PlaylistItem) => {
    // Taking out the only track is easy to do by accident.
    if (items.length === 1) setConfirm({ kind: 'last', item })
    else run(playlistRemove(id, [item.id]))
  }

  const confirmation = {
    clear: {
      title: 'Remove all tracks?',
      description: `Every track will be taken out of “${playlist.name}”. The songs stay in your library.`,
      label: 'Remove all',
      act: () =>
        run(
          playlistRemove(
            id,
            items.map((item) => item.id),
          ),
        ),
    },
    delete: {
      title: 'Delete playlist?',
      description: `“${playlist.name}” will be deleted. The songs stay in your library.`,
      label: 'Delete',
      act: () => {
        playlistDelete(id)
          .then(() => void navigate('/library/playlists'))
          .catch(showError)
      },
    },
    last: {
      title: 'Remove the last track?',
      description: `“${playlist.name}” will be empty.`,
      label: 'Remove',
      act: () => {
        if (confirm?.kind === 'last') run(playlistRemove(id, [confirm.item.id]))
      },
    },
  }
  const asking = confirm ? confirmation[confirm.kind] : undefined

  return (
    <>
      <Header
        title={playlist.name}
        color={detail.color}
        artwork={<Artwork id={detail.artworkId} size={300} className="w-40" />}
      >
        {playlist.description && <p className="mb-1">{playlist.description}</p>}
        <p>
          {plural(playlist.entryCount, 'song')}
          {playlist.durationMs > 0 && ` · ${formatDuration(playlist.durationMs)}`}
        </p>
      </Header>
      <div className="px-6 pb-2">
        <ScopeActions
          scope={scope}
          play
          extraActions={[
            ...offline(
              scope,
              items.some(({ track }) => track.origin !== 'library'),
            ),
            ...(user ? [{ label: 'Edit details', onSelect: () => setEditing(true) }] : []),
            { label: 'Export as M3U8', onSelect: () => exportAs(id, 'm3u8') },
            { label: 'Export as Melody JSON', onSelect: () => exportAs(id, 'json') },
            ...(editable
              ? [
                  {
                    label: 'Remove all tracks',
                    disabled: items.length === 0,
                    onSelect: () => setConfirm({ kind: 'clear' }),
                  },
                ]
              : []),
            ...(user
              ? [{ label: 'Delete playlist', onSelect: () => setConfirm({ kind: 'delete' }) }]
              : []),
          ]}
        />
      </div>
      {items.length === 0 ? (
        <p className="text-muted px-6">
          {playlist.kind === 'most_played'
            ? 'Play some music and your most played songs will show up here.'
            : 'This playlist is empty. Add songs from the menu of any track.'}
        </p>
      ) : (
        <PlaylistTable key={id} detail={detail} onRemove={remove} />
      )}
      {user && <EditPlaylistModal playlist={playlist} open={editing} onOpenChange={setEditing} />}
      <ConfirmModal
        open={asking !== undefined}
        onOpenChange={(open) => !open && setConfirm(null)}
        title={asking?.title ?? ''}
        description={asking?.description ?? ''}
        confirmLabel={asking?.label ?? ''}
        onConfirm={() => asking?.act()}
      />
    </>
  )
}
