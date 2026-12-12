import { useLayoutEffect, useState } from 'react'
import { Link } from 'react-router'
import { queuePlay, type PlayScope } from '../ipc/player'
import { run } from '../run'
import { ActionMenu } from './ActionMenu'
import { Artwork } from './Artwork'
import { queueActions } from './queueActions'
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
  /** The tracks the card stands for. */
  scope: PlayScope
}

/** One linked card, as a list item. */
export function CardItem({ card, kind = 'album' }: { card: Card; kind?: 'album' | 'artist' }) {
  return (
    <div role="listitem" className="group relative">
      <Link to={card.to} className="hover:bg-hover block rounded-md p-3">
        <Artwork id={card.artworkId} size={300} kind={kind} className="w-full" />
        <p className="mt-2 truncate font-semibold" title={card.title}>
          {card.title}
        </p>
        <p className="text-muted truncate text-sm">{card.subtitle}</p>
      </Link>
      <ActionMenu
        label={`Options for ${card.title}`}
        className="bg-window/80 absolute top-4 right-4 opacity-0 group-focus-within:opacity-100 group-hover:opacity-100 data-[state=open]:opacity-100"
        actions={[
          { label: 'Play', onSelect: () => run(queuePlay(card.scope)) },
          ...queueActions(card.scope),
        ]}
      />
    </div>
  )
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
              <CardItem key={card.id} card={card} kind={kind} />
            ))}
          </div>
        ))}
      </div>
    </div>
  )
}
