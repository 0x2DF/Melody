import { keepPreviousData, useQueries } from '@tanstack/react-query'
import { useCallback, useState } from 'react'
import { libraryTracks, type Track, type TrackQuery } from '../ipc/library'

export const PAGE_SIZE = 200

/** A track list loaded a page at a time, as rows come into view. */
export function useTrackPages(query: TrackQuery) {
  const [range, setRange] = useState({ first: 0, last: 0 })
  const first = Math.floor(range.first / PAGE_SIZE)
  const last = Math.floor(range.last / PAGE_SIZE)
  const pages = Array.from({ length: last - first + 1 }, (_, index) => first + index)

  const results = useQueries({
    queries: pages.map((page) => ({
      queryKey: ['library', 'tracks', query, page],
      queryFn: () => libraryTracks({ ...query, offset: page * PAGE_SIZE, limit: PAGE_SIZE }),
      placeholderData: keepPreviousData,
    })),
  })

  const total = results.find((result) => result.data)?.data?.total
  const trackAt = (index: number): Track | undefined =>
    results[Math.floor(index / PAGE_SIZE) - first]?.data?.items[index % PAGE_SIZE]
  const onRange = useCallback((nextFirst: number, nextLast: number) => {
    setRange((current) =>
      current.first === nextFirst && current.last === nextLast
        ? current
        : { first: nextFirst, last: nextLast },
    )
  }, [])

  const failed = results.find((result) => result.error)
  const retry = () => failed?.refetch()

  return { total, trackAt, onRange, error: failed?.error, retry }
}
