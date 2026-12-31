import { defineConfig } from 'e2e';
import base from './e2e.config.ts';
import { entra } from './services/entra.ts';
import { database } from './services/database.ts';

const [target] = base.targets;
const command = target.app.command;

/** The application with sign-in, against a stand-in for Microsoft Entra ID. */
export default defineConfig({
  tests: 'tests-entra/**/*.e2e.ts',
  reporters: ['list'],
  // Apart from the output of the other tests, which would otherwise be replaced.
  output: '.e2e-entra',
  services: { database, entra },
  workers: 1,
  targets: [
    {
      ...target,
      app: {
        url: 'http://127.0.0.1:0',
        command: {
          executable: command.executable,
          env: ({ services }) => ({
            HOST: '127.0.0.1',
            PORT: '{port}',
            DATABASE_URL: services.database.url,
            ...services.entra.env,
            ENTRA_REDIRECT_URL: 'http://127.0.0.1:{port}/auth/callback',
          }),
          log: '.e2e-entra/logs/app.log',
        },
      },
    },
  ],
});
