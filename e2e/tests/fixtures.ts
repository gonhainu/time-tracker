import { test as base } from '@e2e-dev/web';
import type { App, Screen } from 'e2e';
import type config from '../e2e.config.ts';

/** Rows to insert, which refer to each other by name. */
type Data = {
  members?: { name: string; canEnterForOthers?: boolean }[];
  projects?: { product: string; name: string; capitalized?: boolean }[];
  entries?: {
    member: string;
    /** The member unless given. */
    enteredBy?: string;
    product: string;
    project: string;
    date: string;
    minutes: number;
    note?: string;
  }[];
};

type Fixtures = {
  emptyDatabase: void;
  /** Inserts data that a test starts from but does not check the entry of. */
  seed: (data: Data) => Promise<void>;
};

/** `test` for this project. Every test starts with an empty database. */
export const test = base.extend<Fixtures, {}, typeof config>({
  emptyDatabase: [
    async ({ services }, use) => {
      await services.database.reset();
      await use();
    },
    { auto: true },
  ],

  seed: async ({ services }, use) => {
    const { query } = services.database;
    await use(async ({ members = [], projects = [], entries = [] }) => {
      for (const { name, canEnterForOthers = false } of members) {
        await query('INSERT INTO members (name, can_enter_for_others) VALUES ($1, $2)', [
          name,
          canEnterForOthers,
        ]);
      }
      for (const { product, name, capitalized = null } of projects) {
        await query('INSERT INTO products (name) VALUES ($1) ON CONFLICT DO NOTHING', [product]);
        await query(
          `INSERT INTO projects (product_id, name, capitalized)
           SELECT id, $2, $3 FROM products WHERE name = $1`,
          [product, name, capitalized],
        );
      }
      for (const entry of entries) {
        const inserted = await query(
          `INSERT INTO time_entries
             (member_id, entered_by_id, project_id, work_date, minutes, note, created_at)
           SELECT m.id, e.id, p.id, $5, $6, $7, now()
           FROM members m, members e, projects p JOIN products d ON d.id = p.product_id
           WHERE m.name = $1 AND e.name = $2 AND d.name = $3 AND p.name = $4
           RETURNING id`,
          [
            entry.member,
            entry.enteredBy ?? entry.member,
            entry.product,
            entry.project,
            entry.date,
            entry.minutes,
            entry.note ?? '',
          ],
        );
        if (inserted.length !== 1) {
          throw new Error(`No member or project for the entry ${JSON.stringify(entry)}`);
        }
      }
    });
  },
});

/** Makes a member the current user on the page that stands in for sign-in. */
export async function logIn(app: App, screen: Screen, name: string) {
  await app.open('/login');
  await screen.getByRole('button', name).tap();
  await screen.getByRole('heading', '工数入力').waitFor();
}
