import { useState } from 'react'
import { IoClose, IoContract, IoExpand, IoRemove } from 'react-icons/io5'
import { windowClose, windowIsFullscreen, windowMinimize, windowSetFullscreen } from '../ipc/window'
import { showError } from '../notify'
import { run } from '../run'
import { cn } from './cn'

const button =
  'text-muted hover:text-fg grid place-items-center transition-colors focus-visible:outline-offset-[-2px]'

/** The window's own title bar; the system's draws its own. */
export function TitleBar({ style }: { style: string }) {
  const [fullscreen, setFullscreen] = useState(false)
  if (style === 'system') return null

  const bold = style === 'bold'
  const glass = style === 'glass'
  const toggleFullscreen = async () => {
    try {
      const next = !(await windowIsFullscreen())
      await windowSetFullscreen(next)
      setFullscreen(next)
    } catch (error) {
      showError(error)
    }
  }
  const control = cn(
    button,
    glass ? 'size-7 rounded-pill hover:bg-hover' : 'h-full w-11',
    bold && 'text-on-accent/80 hover:text-on-accent hover:bg-black/15',
    !bold && !glass && 'hover:bg-hover',
  )

  return (
    <header
      aria-label="Window"
      data-tauri-drag-region
      className={cn(
        'flex shrink-0 items-center select-none',
        bold && 'bg-accent text-on-accent h-9',
        glass && 'bg-panel/60 mx-2 mt-2 h-10 rounded-panel px-3 backdrop-blur-xl',
        !bold && !glass && 'h-8',
      )}
    >
      <span
        data-tauri-drag-region
        className={cn(
          'flex-1 truncate pl-3 text-xs font-semibold tracking-wide',
          !bold && 'text-muted',
        )}
      >
        Melody
      </span>
      <div className={cn('flex items-center', glass ? 'gap-1' : 'h-full')}>
        <button
          type="button"
          aria-label="Minimize"
          title="Minimize"
          className={control}
          onClick={() => run(windowMinimize())}
        >
          <IoRemove size={16} aria-hidden />
        </button>
        <button
          type="button"
          aria-label={fullscreen ? 'Exit full screen' : 'Full screen'}
          title={fullscreen ? 'Exit full screen' : 'Full screen'}
          className={control}
          onClick={() => void toggleFullscreen()}
        >
          {fullscreen ? <IoContract size={14} aria-hidden /> : <IoExpand size={14} aria-hidden />}
        </button>
        <button
          type="button"
          aria-label="Exit"
          title="Exit"
          className={cn(control, 'hover:bg-danger hover:text-black')}
          onClick={() => run(windowClose())}
        >
          <IoClose size={18} aria-hidden />
        </button>
      </div>
    </header>
  )
}
