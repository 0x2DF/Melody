// Runs the account flow against the local Supabase stack (`pnpm db:start`).
import { execSync, spawnSync } from 'node:child_process'

const status = JSON.parse(
  execSync('pnpm exec supabase status --output json', { encoding: 'utf8' }).replace(/^[^{]*/, ''),
)

const run = spawnSync(
  'cargo',
  ['test', '-p', 'melody-core', 'local_stack', '--', '--ignored', '--nocapture'],
  {
    stdio: 'inherit',
    env: {
      ...process.env,
      MELODY_SUPABASE_URL: status.API_URL,
      MELODY_SUPABASE_KEY: status.PUBLISHABLE_KEY,
      MELODY_TEST_SERVICE_KEY: status.SERVICE_ROLE_KEY,
    },
  },
)
process.exit(run.status ?? 1)
