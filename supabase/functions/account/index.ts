import { createClient } from '@supabase/supabase-js'
import type { Database } from '../_shared/database.types.ts'
import { type AccountBackend, handle } from './handler.ts'

const supabase = createClient<Database>(
  Deno.env.get('SUPABASE_URL')!,
  Deno.env.get('SUPABASE_SERVICE_ROLE_KEY')!,
  { auth: { persistSession: false, autoRefreshToken: false } },
)

const backend: AccountBackend = {
  async userId(accessToken) {
    const { data, error } = await supabase.auth.getUser(accessToken)
    return error ? null : data.user.id
  },
  async avatars(userId) {
    const { data, error } = await supabase.storage.from('avatars').list(userId, { limit: 1000 })
    if (error) throw error
    return data.map((object) => `${userId}/${object.name}`)
  },
  async removeAvatars(paths) {
    const { error } = await supabase.storage.from('avatars').remove(paths)
    if (error) throw error
  },
  async deleteUser(userId) {
    const { error } = await supabase.auth.admin.deleteUser(userId)
    if (error) throw error
  },
}

Deno.serve((request) => handle(request, backend))
