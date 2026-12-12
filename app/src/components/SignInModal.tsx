import { useEffect, useState, type FormEvent } from 'react'
import { authSignInGoogle, authSignInMagicLink, authSignInPassword, authSignUp } from '../ipc/auth'
import { toAppError } from '../ipc/errors'
import { useSessionStore } from '../stores/session'
import { useUiStore } from '../stores/ui'
import { Button } from './Button'
import { Input } from './Input'
import { Modal } from './Modal'

const CHECK_EMAIL = 'Check your email and open the link on this computer.'

function SignInForm() {
  const [creating, setCreating] = useState(false)
  const [email, setEmail] = useState('')
  const [password, setPassword] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [notice, setNotice] = useState<string | null>(null)

  /** Runs one sign-in step, showing what comes of it here. */
  const attempt = async (step: () => Promise<string | null>) => {
    if (busy) return
    setBusy(true)
    setError(null)
    setNotice(null)
    try {
      setNotice(await step())
    } catch (error) {
      setError(toAppError(error).message)
    } finally {
      setBusy(false)
    }
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    void attempt(async () => {
      if (!creating) {
        await authSignInPassword(email, password)
        return null
      }
      return (await authSignUp(email, password)) === 'confirmEmail' ? CHECK_EMAIL : null
    })
  }

  return (
    <div className="flex flex-col gap-4">
      <form onSubmit={submit} className="flex flex-col gap-3">
        <label className="flex flex-col gap-1 text-sm">
          Email
          <Input
            type="email"
            autoComplete="email"
            required
            value={email}
            onChange={(event) => setEmail(event.target.value)}
          />
        </label>
        <label className="flex flex-col gap-1 text-sm">
          Password
          <Input
            type="password"
            autoComplete={creating ? 'new-password' : 'current-password'}
            required
            minLength={creating ? 8 : undefined}
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        </label>
        <Button type="submit" disabled={busy}>
          {creating ? 'Create account' : 'Sign in'}
        </Button>
      </form>
      <div className="flex flex-wrap justify-center gap-2">
        <Button
          variant="ghost"
          disabled={busy || !email}
          onClick={() =>
            void attempt(async () => {
              await authSignInMagicLink(email)
              return CHECK_EMAIL
            })
          }
        >
          Email me a sign-in link
        </Button>
        <Button
          variant="ghost"
          disabled={busy}
          onClick={() =>
            void attempt(async () => {
              await authSignInGoogle()
              return 'Finish signing in in your browser.'
            })
          }
        >
          Continue with Google
        </Button>
      </div>
      {error && (
        <p role="alert" className="text-sm font-semibold">
          {error}
        </p>
      )}
      {notice && (
        <p role="status" className="text-accent text-sm font-semibold">
          {notice}
        </p>
      )}
      <Button variant="ghost" className="text-sm" onClick={() => setCreating(!creating)}>
        {creating ? 'I already have an account' : 'Create an account'}
      </Button>
    </div>
  )
}

export function SignInModal() {
  const open = useUiStore((state) => state.signInOpen)
  const setOpen = useUiStore((state) => state.setSignInOpen)
  const auth = useSessionStore((state) => state.auth)
  const signedIn = Boolean(auth?.user)

  // A sign-in can finish elsewhere, through a link.
  useEffect(() => {
    if (signedIn) setOpen(false)
  }, [signedIn, setOpen])

  return (
    <Modal
      open={open && !signedIn}
      onOpenChange={setOpen}
      title="Sign in to Melody"
      description={
        auth?.sessionEnded
          ? 'Your session ended. Sign in again to use the online features.'
          : 'An account adds catalog sources, Explore, Radio and Jam. Your music stays on this device.'
      }
    >
      {/* Unmounted when closed, so nothing typed is kept. */}
      {auth && !auth.configured ? (
        <p>Accounts are not set up in this build of Melody.</p>
      ) : (
        <SignInForm />
      )}
    </Modal>
  )
}
