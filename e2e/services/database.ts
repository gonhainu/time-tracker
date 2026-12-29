import { execFile } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';
import { defineService } from 'e2e';
import { Client } from 'pg';

const root = fileURLToPath(new URL('../..', import.meta.url));
const app = fileURLToPath(new URL('../../target/debug/time-tracker', import.meta.url));

/**
 * A database created for one run and dropped after it, so the tests never touch the
 * data in the database that `DATABASE_URL` names. That URL only says which server to
 * use, and its role must be allowed to create databases.
 */
export const database = defineService({
  async *start({ signal }) {
    const serverUrl = process.env.DATABASE_URL;
    if (!serverUrl) {
      throw new Error('DATABASE_URL must be set; copy .env.example to .env and run through mise');
    }

    const name = `time_tracker_e2e_${randomBytes(6).toString('hex')}`;
    const url = new URL(serverUrl);
    url.pathname = `/${name}`;

    const server = new Client({ connectionString: serverUrl });
    await server.connect();
    try {
      await server.query(`CREATE DATABASE ${name}`);
      try {
        await promisify(execFile)(app, ['toasty', 'migration', 'apply'], {
          cwd: root,
          env: { ...process.env, DATABASE_URL: url.href },
          signal,
        });

        const client = new Client({ connectionString: url.href });
        await client.connect();
        try {
          yield {
            url: url.href,
            /** Runs one statement, for test data that the screens under test do not create. */
            query: async (text: string, values: (string | number | boolean | null)[] = []) =>
              (await client.query<Record<string, unknown>>(text, values)).rows,
            /** Empties every table the application owns. */
            reset: async () => {
              const { rows } = await client.query<{ name: string }>(
                `SELECT quote_ident(tablename) AS name FROM pg_tables
                 WHERE schemaname = 'public' AND tablename NOT LIKE '\\_\\_toasty%'`,
              );
              if (rows.length === 0) {
                throw new Error('The migrations created no tables.');
              }
              await client.query(
                `TRUNCATE ${rows.map((row) => row.name).join(', ')} RESTART IDENTITY CASCADE`,
              );
            },
          };
        } finally {
          await client.end();
        }
      } finally {
        await server.query(`DROP DATABASE ${name} WITH (FORCE)`);
      }
    } finally {
      await server.end();
    }
  },
});
