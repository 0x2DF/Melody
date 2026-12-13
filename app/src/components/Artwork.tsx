import { useState } from 'react'
import { IoMusicalNotes, IoPerson } from 'react-icons/io5'
import { artworkUrl, type ArtworkSize } from '../ipc/library'
import { cn } from './cn'

interface Props {
  id?: string
  size: ArtworkSize
  /** Shapes the placeholder and the corners. */
  kind?: 'album' | 'artist'
  className?: string
}

/** Decorative: the name it belongs to is always written beside it. */
export function Artwork({ id, size, kind = 'album', className }: Props) {
  const [failed, setFailed] = useState<string>()
  const Placeholder = kind === 'artist' ? IoPerson : IoMusicalNotes
  const shape = cn(
    'bg-elevated aspect-square shrink-0 object-cover',
    kind === 'artist' ? 'rounded-full' : 'rounded-art',
    'skin-art',
    className,
  )
  return id && failed !== id ? (
    <img
      src={artworkUrl(id, size)}
      alt=""
      loading="lazy"
      className={shape}
      onError={() => setFailed(id)}
    />
  ) : (
    <div className={cn(shape, 'text-muted flex items-center justify-center')} aria-hidden>
      <Placeholder className="size-2/5" />
    </div>
  )
}
