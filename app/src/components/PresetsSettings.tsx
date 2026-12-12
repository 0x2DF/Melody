import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { presetsList, presetToggle } from '../ipc/explore'
import { showError } from '../notify'
import { useAccess } from '../stores/session'
import { ViewState } from './ViewState'

function Presets() {
  const client = useQueryClient()
  const presets = useQuery({ queryKey: ['presets'], queryFn: presetsList })
  const toggle = useMutation({
    mutationFn: ({ id, enabled }: { id: string; enabled: boolean }) => presetToggle(id, enabled),
    onSuccess: () => client.invalidateQueries({ queryKey: ['presets'] }),
    onError: showError,
  })
  if (!presets.data) return <ViewState error={presets.error} onRetry={presets.refetch} />

  return (
    <>
      <h3 className="pt-2 font-semibold">Preset sources</h3>
      <p className="text-muted text-sm">Public collections that appear in search and Explore.</p>
      {presets.data.length === 0 && (
        <p className="text-muted text-sm">
          None yet. They arrive once Melody has reached its servers.
        </p>
      )}
      {presets.data.map((preset) => (
        <label key={preset.id} className="flex items-center gap-4">
          <span className="flex-1">
            <span className="block text-sm font-semibold">{preset.name}</span>
            {preset.message && <span className="text-muted block text-xs">{preset.message}</span>}
          </span>
          <input
            type="checkbox"
            role="switch"
            aria-label={`Show ${preset.name}`}
            checked={preset.enabled}
            onChange={(event) => toggle.mutate({ id: preset.id, enabled: event.target.checked })}
            className="accent-accent size-5"
          />
        </label>
      ))}
    </>
  )
}

export function PresetsSettings() {
  return useAccess('explore') ? <Presets /> : null
}
