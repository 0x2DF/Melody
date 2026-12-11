import { useVirtualizer } from '@tanstack/react-virtual'
import { useContext, useLayoutEffect, useRef, useState } from 'react'
import { ScrollContext } from './ScrollContext'

/** Virtualises a list that starts partway down the main view. */
export function useListVirtualizer(count: number, estimate: number) {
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
  })

  return { listRef, virtualizer, margin }
}
