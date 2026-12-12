import type { Settings } from '../ipc/settings'
import { useSetSetting } from '../useSettings'

type Toggle = {
  [K in keyof Settings]: Settings[K] extends boolean ? K : never
}[keyof Settings]

/** An on/off setting with what it does. */
export function SettingSwitch({
  setting,
  label,
  hint,
  value,
}: {
  setting: Toggle
  label: string
  hint: string
  value: boolean
}) {
  const set = useSetSetting(setting)
  return (
    <label className="flex items-center gap-4">
      <span className="flex-1">
        <span className="block font-semibold">{label}</span>
        <span className="text-muted block text-sm">{hint}</span>
      </span>
      <input
        type="checkbox"
        role="switch"
        aria-label={label}
        checked={value}
        onChange={(event) => set.mutate(event.target.checked)}
        className="accent-accent size-5"
      />
    </label>
  )
}
