import { fileURLToPath } from 'node:url';
import { htmlReporter } from '@e2e-dev/html-reporter';
import { web } from '@e2e-dev/web';
import { defineConfig } from 'e2e';
import { database } from './services/database.ts';

// Built by `topcoat asset bundle`, which also puts the assets next to the executable.
const app = fileURLToPath(new URL('../target/debug/time-tracker', import.meta.url));

// Set by run-all.ts, which writes one report for all of its runs at the end. Those runs must
// have the same configuration, or their results cannot be merged.
const partial = process.env.E2E_PARTIAL === '1';

export default defineConfig({
  tests: 'tests/**/*.e2e.ts',
  reporters: partial
    ? ['list']
    : [
        'list',
        // One file that holds its screenshots, so it can be shared by itself.
        htmlReporter({ media: 'embed' }),
        // CI attaches this one to the pull request when many failures make the other too large.
        htmlReporter({ media: 'none', outputFile: '.e2e/report-text.html' }),
      ],
  services: { database },
  // Every test empties the one database, so tests cannot run in parallel. run-all.ts starts
  // several runs instead.
  workers: 1,
  targets: [
    {
      name: 'chromium',
      // Doubles the resolution of screenshots, so text in them stays sharp.
      engine: web({ deviceScaleFactor: 2, locale: 'ja-JP', timezoneId: 'Asia/Tokyo' }),
      app: {
        // Port 0 takes a free port, so a running `topcoat dev` does not get in the way.
        url: 'http://127.0.0.1:0',
        command: {
          executable: app,
          env: ({ services }) => ({
            HOST: '127.0.0.1',
            PORT: '{port}',
            DATABASE_URL: services.database.url,
            // Keeps a registration in .env out of these tests, which pick a member instead.
            ENTRA_TENANT_ID: '',
            ENTRA_CLIENT_ID: '',
            ENTRA_CLIENT_SECRET: '',
            ENTRA_REDIRECT_URL: '',
          }),
          log: '.e2e/logs/app.log',
        },
      },
    },
  ],
});
