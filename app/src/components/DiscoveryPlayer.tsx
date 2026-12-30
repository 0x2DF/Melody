import { useQuery } from '@tanstack/react-query'
import { useEffect, useRef, useState, type FormEvent } from 'react'
import {
  IoCheckmark,
  IoClose,
  IoPlaySkipBack,
  IoPlaySkipForward,
  IoShuffle,
  IoThumbsDownOutline,
} from 'react-icons/io5'
import { MdFavorite, MdFavoriteBorder } from 'react-icons/md'
import {
  discoveryOpen,
  discoveryUpdate,
  discoveryVideos,
  type Discovery,
  type DiscoveryChange,
} from '../ipc/discoveries'
import { toAppError } from '../ipc/errors'
import { run } from '../run'
import { Button } from './Button'
import { cn } from './cn'
import { IconButton } from './IconButton'
import { Input } from './Input'
import { YouTubeFrame } from './YouTubeFrame'

/** How many videos of a song are tried before moving on. */
const TRIES = 3
/** Long enough to read why the song is skipped. */
const SKIP_AFTER_MS = 4000

interface Props {
  song: Discovery
  shuffle: boolean
  onShuffle: () => void
  onPrevious: () => void
  onNext: () => void
  onPlaying: () => void
  /** Whether to go on when this song cannot be played. */
  onUnplayable: () => boolean
  onClose: () => void
}

/** Previews a discovery. Give it a key, as it is about one song. */
export function DiscoveryPlayer({
  song,
  shuffle,
  onShuffle,
  onPrevious,
  onNext,
  onPlaying,
  onUnplayable,
  onClose,
}: Props) {
  const [failed, setFailed] = useState<string[]>([])
  const [choosing, setChoosing] = useState(false)
  const [link, setLink] = useState('')
  const [skipping, setSkipping] = useState(false)
  const search = useQuery({
    queryKey: ['discovery-videos', song.id, song.artist, song.title],
    queryFn: () => discoveryVideos(song.id),
    enabled: choosing || failed.length > 0 || !song.videoId,
    staleTime: Infinity,
    retry: false,
  })
  const found = search.data ?? []
  const videos = [...new Set([song.videoId, ...found.map((video) => video.videoId)])]
    .filter((id) => id !== undefined)
    .slice(0, Math.max(TRIES, 1))
  const videoId = videos.find((id) => !failed.includes(id))
  const searching = search.isFetching && !videoId
  const unplayable = !videoId && !search.isFetching

  // Once per song and set of videos: the parent decides whether to go on.
  const reported = useRef(false)
  const next = useRef(onNext)
  const decide = useRef(onUnplayable)
  useEffect(() => {
    next.current = onNext
    decide.current = onUnplayable
  })
  useEffect(() => {
    if (!unplayable || reported.current) return
    reported.current = true
    if (!decide.current()) return
    setSkipping(true)
  }, [unplayable])
  // Choosing another video calls the skip off.
  const waiting = skipping && !choosing && unplayable
  useEffect(() => {
    if (!waiting) return
    const timer = setTimeout(() => next.current(), SKIP_AFTER_MS)
    return () => clearTimeout(timer)
  }, [waiting])

  const change = (changes: DiscoveryChange) => run(discoveryUpdate(song.id, changes))
  const choose = (video: string) => {
    setFailed([])
    setLink('')
    reported.current = false
    change({ video })
  }
  const paste = (event: FormEvent) => {
    event.preventDefault()
    choose(link)
  }
  const dismiss = () => {
    change({ status: 'dismissed' })
    onNext()
  }
  const title = song.title || 'Unknown title'

  return (
    <section
      aria-label="Preview"
      className="bg-panel/95 border-elevated sticky top-0 z-10 border-b px-6 py-4 backdrop-blur-xl"
    >
      <div className="flex flex-wrap items-start gap-6">
        <div className="bg-window text-muted grid aspect-video w-96 max-w-full shrink-0 place-items-center overflow-hidden rounded-md text-center text-sm">
          {videoId ? (
            <YouTubeFrame
              key={videoId}
              videoId={videoId}
              title={title}
              onPlaying={onPlaying}
              onEnded={onNext}
              onFailed={() => setFailed((ids) => [...ids, videoId])}
            />
          ) : searching ? (
            <p role="status">Finding a video…</p>
          ) : (
            <p role="alert" className="px-6">
              {search.error
                ? toAppError(search.error).message
                : failed.length > 0
                  ? 'YouTube doesn’t let this song play here.'
                  : 'No video was found for this song.'}
              {waiting && ' Skipping…'}
            </p>
          )}
        </div>
        <div className="min-w-60 flex-1">
          <div className="flex items-start gap-2">
            <h2 className="min-w-0 flex-1 text-xl font-bold break-words">{title}</h2>
            <IconButton label="Close preview" icon={IoClose} onClick={onClose} />
          </div>
          <p>{song.artist || 'Unknown artist'}</p>
          <p className="text-muted text-sm">
            {[song.album, song.genre].filter(Boolean).join(' · ')}
          </p>
          {song.note && <p className="text-muted mt-1 text-sm whitespace-pre-line">{song.note}</p>}
          <div className="mt-2 -ml-2 flex flex-wrap items-center">
            <IconButton label="Previous song" icon={IoPlaySkipBack} onClick={onPrevious} />
            <IconButton label="Next song" icon={IoPlaySkipForward} onClick={onNext} />
            <IconButton
              label="Shuffle discoveries"
              icon={IoShuffle}
              pressed={shuffle}
              onClick={onShuffle}
            />
            <IconButton
              label="Favorite discovery"
              icon={song.favorite ? MdFavorite : MdFavoriteBorder}
              pressed={song.favorite}
              onClick={() => change({ favorite: !song.favorite })}
            />
            <IconButton
              label="Added to my library"
              icon={IoCheckmark}
              pressed={song.status === 'added'}
              onClick={() => change({ status: song.status === 'added' ? 'to_listen' : 'added' })}
            />
            <IconButton label="Dismiss" icon={IoThumbsDownOutline} onClick={dismiss} />
          </div>
          <div className="flex flex-wrap gap-x-4">
            <Button
              variant="ghost"
              className="px-0 py-1 text-sm"
              aria-expanded={choosing}
              onClick={() => setChoosing(!choosing)}
            >
              Wrong video?
            </Button>
            <Button
              variant="ghost"
              className="px-0 py-1 text-sm"
              onClick={() => run(discoveryOpen(song.id, videoId ? 'video' : 'search'))}
            >
              {videoId ? 'Open in browser' : 'Search in browser'}
            </Button>
          </div>
        </div>
      </div>
      {choosing && (
        <div className="mt-3 flex flex-col gap-2">
          {search.isFetching && (
            <p role="status" className="text-muted text-sm">
              Searching YouTube…
            </p>
          )}
          {search.error && (
            <p role="alert" className="text-danger text-sm">
              {toAppError(search.error).message}
            </p>
          )}
          <ul aria-label="Videos" className="max-h-48 overflow-y-auto">
            {found.map((video) => (
              <li key={video.videoId}>
                <button
                  type="button"
                  aria-pressed={video.videoId === videoId}
                  onClick={() => choose(video.videoId)}
                  className={cn(
                    'hover:bg-hover w-full rounded-md px-3 py-2 text-left text-sm',
                    video.videoId === videoId && 'text-accent',
                  )}
                >
                  {[video.title, video.channel, video.length].filter(Boolean).join(' · ')}
                </button>
              </li>
            ))}
          </ul>
          <form onSubmit={paste} className="flex flex-wrap items-center gap-2">
            <Input
              aria-label="YouTube link"
              placeholder="Or paste a YouTube link"
              value={link}
              onChange={(event) => setLink(event.target.value)}
              className="max-w-sm"
            />
            <Button type="submit" className="text-sm" disabled={link.trim() === ''}>
              Use link
            </Button>
            <Button
              variant="ghost"
              className="text-sm"
              disabled={search.isFetching}
              onClick={() => void search.refetch()}
            >
              Search again
            </Button>
          </form>
        </div>
      )}
    </section>
  )
}
