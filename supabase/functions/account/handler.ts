/** Deletes the caller's account (SDS §6.14). */

/** What the handler needs from Supabase, so tests can stand in for it. */
export interface AccountBackend {
  /** The user an access token belongs to, or null when it is not valid. */
  userId(accessToken: string): Promise<string | null>
  /** The storage paths of everything in the user's avatar folder. */
  avatars(userId: string): Promise<string[]>
  removeAvatars(paths: string[]): Promise<void>
  /** Profiles and Jam sessions cascade from the auth user. */
  deleteUser(userId: string): Promise<void>
}

const reply = (status: number, body: Record<string, unknown>) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'content-type': 'application/json' },
  })

export async function handle(request: Request, backend: AccountBackend): Promise<Response> {
  if (request.method !== 'DELETE') return reply(405, { error: 'method_not_allowed' })
  const token = request.headers.get('authorization')?.match(/^Bearer (.+)$/i)?.[1]
  try {
    const userId = token ? await backend.userId(token) : null
    if (!userId) return reply(401, { error: 'unauthorized' })
    // The avatar goes first: once the user is gone there is no one to retry.
    const paths = await backend.avatars(userId)
    if (paths.length > 0) await backend.removeAvatars(paths)
    await backend.deleteUser(userId)
    return reply(200, { deleted: true })
  } catch (error) {
    console.error('account deletion failed', error)
    return reply(500, { error: 'deletion_failed' })
  }
}
