import { useLayoutEffect, useState } from 'react'
import { Link } from 'react-router'
import { Artwork } from './Artwork'
import { useListVirtualizer } from './useListVirtualizer'

const MIN_CARD = 180
const GAP = 16
/** The two lines of text and padding under the artwork. */
const CAPTION = 80

export interface Card {
  id: string
  to: string
  title: string
  subtitle: string
  artworkId?: string
}

/** A grid of linked cards, virtualised by row. */
export function CardGrid({
  label,
  cards,
  kind = 'album',
}: {
  label: string
  cards: Card[]
  kind?: 'album' | 'artist'
}) {
  const [width, setWidth] = useState(0)
  const columns = Math.max(1, Math.floor((width + GAP) / (MIN_CARD + GAP)))
  const cardWidth = width > 0 ? (width - GAP * (columns - 1)) / columns : MIN_CARD
  const rowHeight = Math.ceil(cardWidth + CAPTION + GAP)
  const { listRef, virtualizer, margin } = useListVirtualizer(
    Math.ceil(cards.length / columns),
    rowHeight,
  )

  useLayoutEffect(() => {
    const list = listRef.current
    if (!list) return
    const observer = new ResizeObserver(() => setWidth(list.clientWidth))
    observer.observe(list)
    setWidth(list.clientWidth)
    return () => observer.disconnect()
  }, [listRef])
  useLayoutEffect(() => {
    virtualizer.measure()
  }, [virtualizer, rowHeight])

  return (
    <div className="px-6 pb-4">
      <div
        ref={listRef}
        role="list"
        aria-label={label}
        className="relative"
        style={{ height: virtualizer.getTotalSize() }}
      >
        {virtualizer.getVirtualItems().map((row) => (
          <div
            key={row.key}
            role="presentation"
            className="absolute inset-x-0 top-0 grid"
            style={{
              gap: GAP,
              gridTemplateColumns: `repeat(${columns}, minmax(0, 1fr))`,
              transform: `translateY(${row.start - margin}px)`,
            }}
          >
            {cards.slice(row.index * columns, (row.index + 1) * columns).map((card) => (
              <div role="listitem" key={card.id}>
                <Link to={card.to} className="hover:bg-hover block rounded-md p-3">
                  <Artwork id={card.artworkId} size={300} kind={kind} className="w-full" />
                  <p className="mt-2 truncate font-semibold" title={card.title}>
                    {card.title}
                  </p>
                  <p className="text-muted truncate text-sm">{card.subtitle}</p>
                </Link>
              </div>
            ))}
          </div>
        ))}
      </div>
    </div>
  )
}
