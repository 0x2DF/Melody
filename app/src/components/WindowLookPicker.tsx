import type { Settings } from '../ipc/settings'
import { useSetSetting } from '../useSettings'
import { TITLE_BARS, TRANSPARENCIES } from '../windowLook'
import { cn } from './cn'
import { Slider } from './Slider'

interface Choice {
  id: string
  name: string
  hint: string
}

function Choices({
  legend,
  description,
  name,
  choices,
  value,
  onPick,
}: {
  legend: string
  description: string
  name: string
  choices: readonly Choice[]
  value: string
  onPick: (id: string) => void
}) {
  return (
    <fieldset>
      <legend className="mb-2 font-semibold">{legend}</legend>
      <p className="text-muted mb-3 text-sm">{description}</p>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(12rem,1fr))] gap-3">
        {choices.map(({ id, name: label, hint }) => (
          <label
            key={id}
            className={cn(
              'bg-elevated has-focus-visible:outline-accent flex cursor-pointer flex-col rounded-md border-2 border-transparent p-3 has-focus-visible:outline-2',
              value === id && 'border-accent',
            )}
          >
            <input
              type="radio"
              name={name}
              aria-label={label}
              checked={value === id}
              onChange={() => onPick(id)}
              className="sr-only"
            />
            <span className="font-semibold">{label}</span>
            <span className="text-muted text-xs">{hint}</span>
          </label>
        ))}
      </div>
    </fieldset>
  )
}

/** A slider with a named stop for each level, from solid to see-through. */
function TransparencySlider({ value, onPick }: { value: string; onPick: (id: string) => void }) {
  const index = Math.max(
    0,
    TRANSPARENCIES.findIndex(({ id }) => id === value),
  )
  const { name, hint } = TRANSPARENCIES[index]!
  const pick = (next: number) => onPick(TRANSPARENCIES[next]!.id)
  return (
    <fieldset>
      <legend className="mb-2 font-semibold">Transparency</legend>
      <p className="text-muted mb-3 text-sm">How much of your desktop shows through the window.</p>
      <div className="max-w-md">
        <Slider
          label="Transparency"
          value={index}
          max={TRANSPARENCIES.length - 1}
          step={1}
          valueText={name}
          onChange={pick}
        />
        <div className="flex justify-between text-sm">
          {TRANSPARENCIES.map((level, at) => (
            <button
              key={level.id}
              type="button"
              onClick={() => pick(at)}
              className={cn('text-muted hover:text-fg py-1', at === index && 'text-fg font-bold')}
            >
              {level.name}
            </button>
          ))}
        </div>
        <p className="text-muted mt-1 text-xs">{hint}</p>
      </div>
    </fieldset>
  )
}

/** The window's title bar, as a radio group, and how see-through it is, as a slider. */
export function WindowLookPicker({ settings }: { settings: Settings }) {
  const titleBar = useSetSetting('ui.titleBar')
  const transparency = useSetSetting('ui.transparency')
  return (
    <>
      <Choices
        legend="Title bar"
        description="The strip at the top of the window, with minimize, full screen and exit."
        name="title-bar"
        choices={TITLE_BARS}
        value={settings['ui.titleBar']}
        onPick={titleBar.mutate}
      />
      <TransparencySlider value={settings['ui.transparency']} onPick={transparency.mutate} />
    </>
  )
}
