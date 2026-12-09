import { execFile } from 'node:child_process'
import { promisify } from 'node:util'

const run = promisify(execFile)

export type PersonaName = 'team' | 'demo'

export type Named = { id: string; slug: string; name: string }
export type Person = { id: string; email: string }
export type Secret = { id: string; secret: string }

/** What `bizkit dev seed` prints. */
export type World = {
  ns: string
  workspace: Named
  admin: Person
  member: Person
  project: Named
  read_token: Secret
  write_token: Secret
  invite: { id: string; url: string }
}

/** A namespace per worker and retry, so a retry never meets a half-seeded one. */
export function newNamespace(workerIndex: number, retry: number): string {
  const random = Math.random().toString(36).replace(/[^a-z0-9]/g, '').padEnd(6, '0').slice(0, 6)
  return `w${workerIndex}r${retry}${random}`
}

function seedCommand(): string[] {
  const cmd = process.env.E2E_SEED_CMD
  if (!cmd) {
    throw new Error('E2E_SEED_CMD is not set; run the suite through `mise run test:e2e`')
  }
  return cmd.split(' ').filter(Boolean)
}

/** Seeds `persona` under `namespace` by running the seed command. */
export async function seedPersona(persona: PersonaName, namespace: string): Promise<World> {
  const [bin, ...args] = seedCommand()
  const { stdout } = await run(bin!, [...args, 'seed', '--persona', persona, '--ns', namespace])
  return JSON.parse(stdout) as World
}
