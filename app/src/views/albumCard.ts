import type { Card } from '../components/CardGrid'
import type { Album } from '../ipc/library'

export const albumCard = (album: Album): Card => ({
  id: album.id,
  to: `/album/${album.id}`,
  title: album.name,
  subtitle: album.year ? `${album.year} · ${album.artist}` : album.artist,
  artworkId: album.artworkId,
  scope: { kind: 'album', id: album.id },
})
