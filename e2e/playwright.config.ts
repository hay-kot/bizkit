import { defineConfig, devices } from '@playwright/test'

// No webServer: scripts/test-e2e.sh starts the server, then sets BASE_URL and
// E2E_SEED_CMD.
export default defineConfig({
  testDir: 'tests',
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 2 : 0,
  workers: process.env.E2E_WORKERS || '50%',
  reporter: process.env.CI ? [['github'], ['html', { open: 'never' }]] : [['list']],
  use: {
    baseURL: process.env.BASE_URL,
    trace: 'on-first-retry',
    ...devices['Desktop Chrome'],
    // The app turns its motion off for reduced motion, so a test never waits on or races an animation.
    contextOptions: { reducedMotion: 'reduce' },
  },
  projects: [
    { name: 'smoke', testDir: 'tests/smoke' },
    { name: 'workflows', testDir: 'tests/workflows' },
  ],
})
