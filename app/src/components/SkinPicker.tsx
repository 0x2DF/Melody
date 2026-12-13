import { SKINS, skinIcon } from '../skins'
import { useSetSetting } from '../useSettings'
import { cn } from './cn'

/** A radio group of skins, each shown with its icon. */
export function SkinPicker({ value }: { value: string }) {
  const set = useSetSetting('ui.skin')
  return (
    <fieldset>
      <legend className="mb-2 font-semibold">Skin</legend>
      <p className="text-muted mb-3 text-sm">
        Changes colours, type and shapes, and the window and taskbar icon while Melody runs.
      </p>
      <div className="grid grid-cols-[repeat(auto-fill,minmax(14rem,1fr))] gap-3">
        {SKINS.map(({ id, name, hint }) => (
          <label
            key={id}
            className={cn(
              'bg-elevated has-focus-visible:outline-accent flex cursor-pointer items-center gap-3 rounded-md border-2 border-transparent p-3 has-focus-visible:outline-2',
              value === id && 'border-accent',
            )}
          >
            <input
              type="radio"
              name="skin"
              aria-label={name}
              checked={value === id}
              onChange={() => set.mutate(id)}
              className="sr-only"
            />
            <img src={skinIcon(id)} alt="" className="size-10 shrink-0" />
            <span className="min-w-0">
              <span className="block font-semibold">{name}</span>
              <span className="text-muted block text-xs">{hint}</span>
            </span>
          </label>
        ))}
      </div>
    </fieldset>
  )
}
