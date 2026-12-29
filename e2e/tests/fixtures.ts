import { test as base } from '@e2e-dev/web';
import type config from '../e2e.config.ts';

/** `test` for this project. Every test starts with an empty database. */
export const test = base.extend<{ emptyDatabase: void }, {}, typeof config>({
  emptyDatabase: [
    async ({ services }, use) => {
      await services.database.reset();
      await use();
    },
    { auto: true },
  ],
});
