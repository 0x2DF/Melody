import { IoHeart, IoHeartOutline } from 'react-icons/io5'
import type { Track } from '../ipc/library'
import { favoriteToggle } from '../ipc/playlists'
import { once } from '../once'
import { showError } from '../notify'
import { useFavoriteIds } from '../usePlaylists'
import { IconButton } from './IconButton'

/** The heart that puts a track in Favorites or takes it out. */
export function LikeButton({
  track,
  size,
  className,
}: {
  track: Track
  size?: number
  className?: string
}) {
  const favorite = useFavoriteIds().data?.has(track.id) ?? false
  return (
    <IconButton
      label="Favorite"
      icon={favorite ? IoHeart : IoHeartOutline}
      size={size}
      pressed={favorite}
      // A track the library no longer holds cannot be marked.
      disabled={!track.albumId}
      className={className}
      onClick={() => once(`favorite:${track.id}`, () => favoriteToggle(track.id).catch(showError))}
    />
  )
}
