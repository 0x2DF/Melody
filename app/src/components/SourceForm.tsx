import { useMutation, useQueryClient } from '@tanstack/react-query'
import { useState, type FormEvent, type ReactNode } from 'react'
import { toAppError } from '../ipc/errors'
import { sourceAdd, sourceUpdate, type Source, type SourceAuth } from '../ipc/sources'
import { Button } from './Button'
import { Input } from './Input'

type Kind = 'manifest' | 'subsonic'
type SignIn = SourceAuth['type'] | 'keep'

const SIGN_INS: Record<Kind, [SignIn, string][]> = {
  manifest: [
    ['none', 'None'],
    ['basic', 'User name and password'],
    ['bearer', 'Token'],
    ['headers', 'Custom header'],
  ],
  subsonic: [
    ['basic', 'User name and password'],
    ['api_key', 'API key'],
  ],
}

const SELECT = 'border-control bg-elevated rounded-md border px-3 py-2 text-sm font-normal'

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="flex flex-col gap-1 text-sm font-semibold">
      {label}
      {children}
    </label>
  )
}

/** Adds a source, or changes `source`. Credentials are never read back. */
export function SourceForm({ source, onDone }: { source?: Source; onDone: () => void }) {
  const client = useQueryClient()
  const [kind, setKind] = useState<Kind>(source?.kind === 'subsonic' ? 'subsonic' : 'manifest')
  const [name, setName] = useState(source?.name ?? '')
  const [url, setUrl] = useState(source?.url ?? '')
  const [signIn, setSignIn] = useState<SignIn>(source ? 'keep' : 'none')
  const [first, setFirst] = useState('')
  const [secret, setSecret] = useState('')

  const auth = (): SourceAuth | undefined => {
    switch (signIn) {
      case 'keep':
        return undefined
      case 'none':
        return { type: 'none' }
      case 'basic':
        return { type: 'basic', username: first, password: secret }
      case 'bearer':
        return { type: 'bearer', token: secret }
      case 'headers':
        return { type: 'headers', headers: { [first.trim()]: secret } }
      case 'api_key':
        return { type: 'api_key', key: secret }
    }
  }
  const save = useMutation({
    mutationFn: () =>
      source
        ? sourceUpdate(source.id, { name, url, auth: auth() })
        : sourceAdd({ kind, name: name.trim() || undefined, url, auth: auth() }),
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: ['sources'] })
      onDone()
    },
  })
  const choices: [SignIn, string][] = [
    ...(source ? [['keep', 'Keep as it is'] as [SignIn, string]] : []),
    ...SIGN_INS[kind],
  ]
  const submit = (event: FormEvent) => {
    event.preventDefault()
    save.mutate()
  }
  const chooseKind = (next: Kind) => {
    setKind(next)
    setSignIn(next === 'subsonic' ? 'basic' : 'none')
  }
  const firstLabel = signIn === 'basic' ? 'User name' : 'Header name'
  const secretLabel = signIn === 'basic' ? 'Password' : 'Secret'

  return (
    <form onSubmit={submit} className="flex flex-col gap-3">
      {!source && (
        <Field label="Kind">
          <select
            aria-label="Kind"
            className={SELECT}
            value={kind}
            onChange={(event) => chooseKind(event.target.value as Kind)}
          >
            <option value="manifest">Melody manifest</option>
            <option value="subsonic">Subsonic server</option>
          </select>
        </Field>
      )}
      <Field label="Address">
        <Input
          aria-label="Address"
          type="url"
          required
          placeholder={
            kind === 'manifest'
              ? 'https://example.com/music/melody-manifest.json'
              : 'https://music.example.com'
          }
          value={url}
          onChange={(event) => setUrl(event.target.value)}
        />
      </Field>
      <Field label="Name (optional)">
        <Input aria-label="Name" value={name} onChange={(event) => setName(event.target.value)} />
      </Field>
      <Field label="Sign-in">
        <select
          aria-label="Sign-in"
          className={SELECT}
          value={signIn}
          onChange={(event) => setSignIn(event.target.value as SignIn)}
        >
          {choices.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </select>
      </Field>
      {(signIn === 'basic' || signIn === 'headers') && (
        <Field label={firstLabel}>
          <Input
            aria-label={firstLabel}
            autoComplete="off"
            required
            value={first}
            onChange={(event) => setFirst(event.target.value)}
          />
        </Field>
      )}
      {signIn !== 'keep' && signIn !== 'none' && (
        <Field label={secretLabel}>
          <Input
            aria-label={secretLabel}
            type="password"
            autoComplete="off"
            required
            value={secret}
            onChange={(event) => setSecret(event.target.value)}
          />
        </Field>
      )}
      <p className="text-muted text-sm">
        Only add music you have the right to use. You are responsible for what your sources hold.
      </p>
      {save.error && (
        <p role="alert" className="text-sm">
          {toAppError(save.error).message}
        </p>
      )}
      <Button type="submit" className="self-end" disabled={save.isPending}>
        {source ? 'Save' : 'Add source'}
      </Button>
    </form>
  )
}
