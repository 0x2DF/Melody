import { deepStrictEqual, strictEqual } from 'node:assert/strict'
import { type AccountBackend, handle } from './handler.ts'

function fake(overrides: Partial<AccountBackend> = {}) {
  const calls: string[] = []
  const backend: AccountBackend = {
    userId: (token) => Promise.resolve(token === 'good' ? 'user-1' : null),
    avatars: (userId) => Promise.resolve([`${userId}/a.jpg`]),
    removeAvatars: (paths) => {
      calls.push(`remove ${paths.join(',')}`)
      return Promise.resolve()
    },
    deleteUser: (userId) => {
      calls.push(`delete ${userId}`)
      return Promise.resolve()
    },
    ...overrides,
  }
  return { backend, calls }
}

const request = (token?: string, method = 'DELETE') =>
  new Request('http://localhost/account', {
    method,
    headers: token ? { authorization: `Bearer ${token}` } : {},
  })

Deno.test('deletes the avatar, then the user', async () => {
  const { backend, calls } = fake()
  const response = await handle(request('good'), backend)
  strictEqual(response.status, 200)
  deepStrictEqual(calls, ['remove user-1/a.jpg', 'delete user-1'])
})

Deno.test('refuses a missing or invalid token', async () => {
  for (const token of [undefined, 'bad']) {
    const { backend, calls } = fake()
    strictEqual((await handle(request(token), backend)).status, 401)
    deepStrictEqual(calls, [])
  }
})

Deno.test('refuses other methods', async () => {
  const { backend, calls } = fake()
  strictEqual((await handle(request('good', 'POST'), backend)).status, 405)
  deepStrictEqual(calls, [])
})

Deno.test('keeps the user when the avatar cannot be removed', async () => {
  const { backend, calls } = fake({ removeAvatars: () => Promise.reject(new Error('down')) })
  strictEqual((await handle(request('good'), backend)).status, 500)
  deepStrictEqual(calls, [])
})
