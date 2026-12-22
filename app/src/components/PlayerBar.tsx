import { IoList } from 'react-icons/io5'
import { TbMicrophone2, TbPictureInPicture } from 'react-icons/tb'
import { useNavigate } from 'react-router'
import { queueClear, queueRemove, type PlayerState, type QueueItem } from '../ipc/player'
import { miniPlayerOpen } from '../ipc/window'
import { run } from '../run'
import { useUiStore } from '../stores/ui'
import { ActionMenu } from './ActionMenu'
import { Artwork } from './Artwork'
import { Box } from './Box'
import { IconButton } from './IconButton'
import { LikeButton } from './LikeButton'
import { revealActions } from './revealActions'
import { SeekBar, TransportControls, VolumeControl } from './PlayerControls'

export function PlayerBar({ player, current }: { player: PlayerState; current: QueueItem }) {
  const navigate = useNavigate()
  const { queueOpen, detailsOpen, setQueueOpen, setDetailsOpen, setPlaylistDialog } = useUiStore()
  const { track, entryId } = current

  return (
    <Box
      role="region"
      aria-label="Player"
      className="grid grid-cols-[minmax(0,1fr)_minmax(0,2fr)_minmax(0,1fr)] items-center gap-4 px-4 py-2"
    >
      <div className="flex min-w-0 items-center gap-2">
        <button
          type="button"
          aria-label="Show now playing"
          onClick={() => setDetailsOpen(!detailsOpen)}
          className="hover:bg-hover flex min-w-0 items-center gap-3 rounded-md p-1 text-left"
        >
          <Artwork id={track.artworkId} size={64} className="size-12" />
          <span className="min-w-0">
            <span className="block truncate text-sm font-semibold">{track.title}</span>
            <span className="text-muted block truncate text-xs">{track.artist}</span>
          </span>
        </button>
        <LikeButton track={track} />
      </div>
      <div className="min-w-0">
        <TransportControls player={player} />
        <SeekBar />
      </div>
      <div className="flex items-center justify-end">
        <IconButton label="Lyrics" icon={TbMicrophone2} onClick={() => setDetailsOpen(true)} />
        <IconButton
          label="Queue"
          icon={IoList}
          pressed={queueOpen}
          onClick={() => setQueueOpen(!queueOpen)}
        />
        <VolumeControl player={player} />
        <IconButton
          label="Mini player"
          icon={TbPictureInPicture}
          onClick={() => run(miniPlayerOpen())}
        />
        <ActionMenu
          label="More options"
          actions={[
            {
              label: 'Add to playlist',
              disabled: !track.albumId,
              playlistScope: { kind: 'tracks', ids: [track.id] },
            },
            ...revealActions(track),
            { label: 'Remove from queue', onSelect: () => run(queueRemove(entryId)) },
            {
              label: 'Go to album',
              disabled: !track.albumId,
              onSelect: () => void navigate(`/album/${track.albumId}`),
            },
            {
              label: 'Go to artist',
              disabled: !track.artistId,
              onSelect: () => void navigate(`/artist/${track.artistId}`),
            },
            { label: 'Clear queue', onSelect: () => run(queueClear()) },
            {
              label: 'Save queue as playlist',
              onSelect: () => setPlaylistDialog({ fromQueue: true }),
            },
          ]}
        />
      </div>
    </Box>
  )
}
