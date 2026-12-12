import { defaultRangeExtractor, useVirtualizer, type Range } from '@tanstack/react-virtual'
import { useContext, useLayoutEffect, useRef, useState } from 'react'
import { ScrollContext } from './ScrollContext'

/** Virtualises a list that starts partway down the main view. `keep` is a row
    that stays mounted wherever the list is scrolled, such as one being dragged. */
export function useListVirtualizer(count: number, estimate: number, keep = -1) {
  const scroll = useContext(ScrollContext)
  const listRef = useRef<HTMLDivElement>(null)
  const [margin, setMargin] = useState(0)

  // What sits above the list (headers, banners) can change height at any time,
  // so measure after every render. It settles, as an equal value is ignored.
  // eslint-disable-next-line react-hooks/exhaustive-deps
  useLayoutEffect(() => {
    const list = listRef.current
    if (!list || !scroll) return
    const next = Math.round(
      list.getBoundingClientRect().top - scroll.getBoundingClientRect().top + scroll.scrollTop,
    )
    setMargin((current) => (current === next ? current : next))
  })

  // The React Compiler is not used, so there is nothing for it to skip.
  // eslint-disable-next-line react-hooks/incompatible-library
  const virtualizer = useVirtualizer({
    count,
    getScrollElement: () => scroll,
    estimateSize: () => estimate,
    overscan: 8,
    scrollMargin: margin,
    rangeExtractor: (range: Range) => {
      const shown = defaultRangeExtractor(range)
      return keep < 0 || shown.includes(keep) ? shown : [...shown, keep].sort((a, b) => a - b)
    },
  })

  return { listRef, virtualizer, margin }
}
