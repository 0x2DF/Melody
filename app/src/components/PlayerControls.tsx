import { useState } from 'react'
import {
  IoPause,
  IoPlay,
  IoPlaySkipBack,
  IoPlaySkipForward,
  IoRepeat,
  IoShuffle,
  IoVolumeHigh,
  IoVolumeMute,
} from 'react-icons/io5'
import { TbRepeatOnce } from 'react-icons/tb'
import { formatDuration } from '../format'
import {
  next,
  previous,
  seek,
  setMuted,
  setRepeat,
  setShuffle,
  setVolume,
  toggle,
  type PlayerState,
  type Repeat,
} from '../ipc/player'
import { showError } from '../notify'
import { once } from '../once'
import { run } from '../run'
import { usePlayerStore } from '../stores/player'
import { IconButton } from './IconButton'
import { Slider } from './Slider'

const REPEAT: Record<Repeat, { label: string; next: Repeat }> = {
  off: { label: 'Repeat is off', next: 'all' },
  all: { label: 'Repeating the queue', next: 'one' },
  one: { label: 'Repeating this track', next: 'off' },
}

export function TransportControls({ player }: { player: PlayerState }) {
  const playing = player.status === 'playing'
  const repeat = REPEAT[player.repeat]
  return (
    <div className="flex items-center justify-center gap-2">
      <IconButton
        label="Shuffle"
        icon={IoShuffle}
        pressed={player.shuffle}
        onClick={() => once('shuffle', () => setShuffle(!player.shuffle).catch(showError))}
      />
      <IconButton label="Previous" icon={IoPlaySkipBack} onClick={() => run(previous())} />
      <IconButton
        label={playing ? 'Pause' : 'Play'}
        icon={playing ? IoPause : IoPlay}
        onClick={() => once('toggle', () => toggle().catch(showError))}
        className="bg-fg text-window hover:text-window hover:opacity-80"
      />
      <IconButton label="Next" icon={IoPlaySkipForward} onClick={() => run(next())} />
      <IconButton
        label={repeat.label}
        icon={player.repeat === 'one' ? TbRepeatOnce : IoRepeat}
        pressed={player.repeat !== 'off'}
        onClick={() => run(setRepeat(repeat.next))}
      />
    </div>
  )
}

const clock = (ms: number) => formatDuration(Math.floor(ms / 1000) * 1000)

export function SeekBar() {
  const position = usePlayerStore((state) => state.positionMs)
  const duration = usePlayerStore((state) => state.durationMs)
  // While the thumb is held, it stays where the listener has it.
  const [held, setHeld] = useState<number>()
  const shown = held ?? position

  return (
    <div className="text-muted flex items-center gap-2 text-xs tabular-nums">
      <span className="w-12 text-right">{clock(shown)}</span>
      <Slider
        label="Seek"
        value={Math.min(shown, duration ?? 0)}
        max={duration || 1}
        step={1000}
        disabled={!duration}
        valueText={clock(shown)}
        onChange={setHeld}
        onCommit={(value) => {
          setHeld(undefined)
          usePlayerStore.setState({ positionMs: value })
          run(seek(value))
        }}
      />
      <span className="w-12">{duration === undefined ? '–:––' : clock(duration)}</span>
    </div>
  )
}

export function VolumeControl({ player }: { player: PlayerState }) {
  const volume = player.muted ? 0 : player.volume
  return (
    <div className="flex items-center gap-1">
      <IconButton
        label={player.muted ? 'Unmute' : 'Mute'}
        icon={volume === 0 ? IoVolumeMute : IoVolumeHigh}
        onClick={() => once('mute', () => setMuted(!player.muted).catch(showError))}
      />
      <div className="w-24">
        <Slider
          label="Volume"
          value={volume}
          step={0.01}
          valueText={`${Math.round(volume * 100)}%`}
          onChange={(value) => run(setVolume(value))}
        />
      </div>
    </div>
  )
}
