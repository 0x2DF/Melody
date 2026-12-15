import { useState, type ReactNode } from 'react'
import { AccountSettings } from '../components/AccountSettings'
import { Button } from '../components/Button'
import { ConfirmModal } from '../components/ConfirmModal'
import { DataSettings } from '../components/DataSettings'
import { Header } from '../components/Header'
import { OfflineSettings } from '../components/OfflineSettings'
import { PresetsSettings } from '../components/PresetsSettings'
import { ScanFolders } from '../components/ScanFolders'
import { SettingSwitch } from '../components/SettingSwitch'
import { SkinPicker } from '../components/SkinPicker'
import { WindowLookPicker } from '../components/WindowLookPicker'
import { SourcesSettings } from '../components/SourcesSettings'
import { ViewState } from '../components/ViewState'
import { SHORTCUTS } from '../hooks/useShortcuts'
import type { Settings } from '../ipc/settings'
import { showSuccess } from '../notify'
import { useFolders } from '../useLibrary'
import { useResetSettings, useSetSetting, useSettings } from '../useSettings'

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={`${title} settings`} className="flex flex-col gap-3">
      <h2 className="text-2xl font-bold">{title}</h2>
      {children}
    </section>
  )
}

function Library() {
  const folders = useFolders()
  return folders.data ? (
    <ScanFolders folders={folders.data} />
  ) : (
    <ViewState error={folders.error} onRetry={folders.refetch} />
  )
}

const BEHAVIOURS = [
  { value: 'replace', label: 'Replace the queue', hint: 'The whole list plays, from that track.' },
  { value: 'add', label: 'Add to the queue', hint: 'Only that track joins the end.' },
] as const

function Playback({ settings }: { settings: Settings }) {
  const setBehaviour = useSetSetting('playback.queueBehaviour')
  return (
    <>
      <fieldset className="flex flex-col gap-2">
        <legend className="mb-2 font-semibold">When you pick a track in a list</legend>
        {BEHAVIOURS.map(({ value, label, hint }) => (
          <label key={value} className="flex items-center gap-3">
            <input
              type="radio"
              name="queue-behaviour"
              aria-label={label}
              checked={settings['playback.queueBehaviour'] === value}
              onChange={() => setBehaviour.mutate(value)}
              className="accent-accent size-4"
            />
            <span>
              {label}
              <span className="text-muted block text-sm">{hint}</span>
            </span>
          </label>
        ))}
      </fieldset>
      <SettingSwitch
        setting="playback.gapless"
        label="Gapless playback"
        hint="Run each track into the next without a pause."
        value={settings['playback.gapless']}
      />
      <SettingSwitch
        setting="playback.replayGain"
        label="Volume normalisation"
        hint="Even out loudness using ReplayGain tags, from the next track on."
        value={settings['playback.replayGain']}
      />
    </>
  )
}

function Shortcuts() {
  return (
    <>
      <p className="text-muted text-sm">
        These work while Melody has focus and you are not typing or in a menu or dialog.
      </p>
      <table className="w-full text-sm">
        <thead className="text-muted text-left">
          <tr>
            <th scope="col" className="py-1 font-normal">
              Keys
            </th>
            <th scope="col" className="py-1 font-normal">
              Action
            </th>
          </tr>
        </thead>
        <tbody>
          {SHORTCUTS.map(({ keys, action }) => (
            <tr key={action} className="border-elevated border-t">
              <td className="py-2 pr-4">
                <span className="flex flex-wrap gap-2">
                  {keys.map((key) => (
                    <kbd key={key} className="bg-elevated rounded-sm px-2 py-0.5 font-sans">
                      {key}
                    </kbd>
                  ))}
                </span>
              </td>
              <td>{action}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </>
  )
}

function Reset() {
  const reset = useResetSettings()
  const [confirming, setConfirming] = useState(false)
  return (
    <>
      <p className="text-muted text-sm">
        Put every setting back to how it started. Your playlists and folders are kept.
      </p>
      <Button className="self-start" onClick={() => setConfirming(true)}>
        Reset settings
      </Button>
      <ConfirmModal
        open={confirming}
        onOpenChange={setConfirming}
        title="Reset settings?"
        description="Every setting goes back to its default. Your playlists and folders are kept."
        confirmLabel="Reset"
        onConfirm={() =>
          reset.mutate(undefined, { onSuccess: () => showSuccess('Settings were reset.') })
        }
      />
    </>
  )
}

export function SettingsView() {
  const settings = useSettings()
  return (
    <>
      <Header title="Settings" />
      <div className="flex max-w-3xl flex-col gap-10 px-6 pb-8">
        <Section title="Appearance">
          {settings.data && <SkinPicker value={settings.data['ui.skin']} />}
          {settings.data && <WindowLookPicker settings={settings.data} />}
        </Section>
        <Section title="Library">
          <Library />
        </Section>
        <Section title="Playback">
          {settings.data ? (
            <Playback settings={settings.data} />
          ) : (
            <ViewState error={settings.error} onRetry={settings.refetch} />
          )}
        </Section>
        <Section title="Sources">
          <SourcesSettings />
          <PresetsSettings />
        </Section>
        <Section title="Offline cache">
          {settings.data && <OfflineSettings settings={settings.data} />}
        </Section>
        <Section title="Data">
          <DataSettings />
        </Section>
        <Section title="Account">
          <AccountSettings />
        </Section>
        <Section title="Shortcuts">
          <Shortcuts />
        </Section>
        <Section title="Reset">
          <Reset />
        </Section>
      </div>
    </>
  )
}
