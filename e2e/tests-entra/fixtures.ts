import { test as base } from '@e2e-dev/web';
import type { App, Screen } from 'e2e';
import type config from '../e2e.entra.config.ts';

/** `test` for the application with sign-in. Every test starts with an empty database. */
export const test = base.extend<{ emptyDatabase: void }, {}, typeof config>({
  emptyDatabase: [
    async ({ services }, use) => {
      await services.database.reset();
      await use();
    },
    { auto: true },
  ],
});

/** The button that leads to the stand-in for Entra ID. */
export const button = 'Microsoftでサインイン';

/** Signs in as whoever the stand-in for Entra ID was told to answer with. */
export async function signIn(app: App, screen: Screen, path = '/time') {
  await app.open(path);
  await screen.getByRole('button', button).tap();
}
