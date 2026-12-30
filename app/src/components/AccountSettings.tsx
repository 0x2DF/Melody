import { useMutation } from '@tanstack/react-query'
import { useState, type FormEvent } from 'react'
import {
  accountDelete,
  accountSetAvatar,
  accountUpdate,
  authSignOut,
  type AuthState,
  type UserSession,
} from '../ipc/auth'
import { discoveriesUnsent } from '../ipc/discoveries'
import { plural } from '../format'
import { showError, showSuccess } from '../notify'
import { useSessionStore } from '../stores/session'
import { useUiStore } from '../stores/ui'
import { Avatar } from './Avatar'
import { Button } from './Button'
import { ConfirmModal } from './ConfirmModal'
import { Input } from './Input'
import { TIER_NAMES } from './tiers'
import { ViewState } from './ViewState'

function DisplayName({ user }: { user: UserSession }) {
  // Null until edited, so a change from elsewhere shows up.
  const [edited, setEdited] = useState<string | null>(null)
  const name = edited ?? user.displayName
  const save = useMutation({
    mutationFn: accountUpdate,
    onSuccess: () => {
      setEdited(null)
      showSuccess('Your name was saved.')
    },
    onError: showError,
  })
  const submit = (event: FormEvent) => {
    event.preventDefault()
    save.mutate(name)
  }
  return (
    <form onSubmit={submit} className="flex items-end gap-2">
      <label className="flex flex-1 flex-col gap-1 text-sm">
        Display name
        <Input
          required
          maxLength={80}
          value={name}
          onChange={(event) => setEdited(event.target.value)}
        />
      </label>
      <Button type="submit" disabled={save.isPending || name.trim() === user.displayName}>
        Save
      </Button>
    </form>
  )
}

function SignedIn({ auth, user }: { auth: AuthState; user: UserSession }) {
  const [deleting, setDeleting] = useState(false)
  const [unsent, setUnsent] = useState(0)
  const avatar = useMutation({ mutationFn: accountSetAvatar, onError: showError })
  const signOut = useMutation({ mutationFn: authSignOut, onError: showError })
  // Signing out drops this device's copy of the discoveries.
  const askToSignOut = useMutation({
    mutationFn: discoveriesUnsent,
    onSuccess: (count) => (count > 0 ? setUnsent(count) : signOut.mutate()),
    onError: showError,
  })
  const remove = useMutation({
    mutationFn: accountDelete,
    onSuccess: () => showSuccess('Your account was deleted.'),
    onError: showError,
  })

  return (
    <>
      {!auth.reachable && (
        <p role="status" className="text-sm">
          Melody&apos;s servers can&apos;t be reached, so online features are unavailable.
        </p>
      )}
      <div className="flex items-center gap-4">
        <Avatar user={user} className="size-20 text-2xl" />
        <div className="min-w-0">
          <p className="truncate">{user.email}</p>
          <p className="text-muted text-sm">{TIER_NAMES[user.tier]}</p>
          <Button
            variant="ghost"
            className="px-0"
            disabled={avatar.isPending}
            onClick={() => avatar.mutate()}
          >
            Change picture
          </Button>
        </div>
      </div>
      <DisplayName user={user} />
      <p className="text-muted text-sm">
        Signing out or deleting your account keeps the music, playlists and settings on this device.
        Your discoveries stay in your account until you delete it.
      </p>
      <div className="flex gap-2">
        <Button
          disabled={signOut.isPending || askToSignOut.isPending}
          onClick={() => askToSignOut.mutate()}
        >
          Sign out
        </Button>
        <Button variant="ghost" disabled={remove.isPending} onClick={() => setDeleting(true)}>
          Delete account
        </Button>
      </div>
      <ConfirmModal
        open={unsent > 0}
        onOpenChange={(open) => !open && setUnsent(0)}
        title="Sign out and lose changes?"
        description={`Changes to ${plural(unsent, 'discovery', 'discoveries')} have not reached your account yet. Signing out now loses them.`}
        confirmLabel="Sign out"
        onConfirm={() => signOut.mutate()}
      />
      <ConfirmModal
        open={deleting}
        onOpenChange={setDeleting}
        title="Delete your account?"
        description="Your account, picture and discoveries are removed from Melody's servers for good. This cannot be undone."
        confirmLabel="Delete account"
        onConfirm={() => remove.mutate()}
      />
    </>
  )
}

export function AccountSettings() {
  const auth = useSessionStore((state) => state.auth)
  const openSignIn = useUiStore((state) => state.setSignInOpen)
  if (!auth) return <ViewState error={null} onRetry={() => undefined} />
  if (auth.user) return <SignedIn auth={auth} user={auth.user} />
  return (
    <>
      <p className="text-muted text-sm">
        {auth.configured
          ? 'You are not signed in. An account adds the online features.'
          : 'Accounts are not set up in this build of Melody.'}
      </p>
      {auth.configured && (
        <Button className="self-start" onClick={() => openSignIn(true)}>
          Sign in
        </Button>
      )}
    </>
  )
}
