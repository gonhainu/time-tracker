/**
 * Runs every test, several at a time, and merges the results into one report.
 *
 * Every test empties the database, so one application cannot serve two tests at once, and e2e
 * starts one application for all workers of a run. Each shard is a run of its own instead,
 * which brings its own database and application.
 */
import { spawn } from 'node:child_process';
import { appendFile, cp, readFile, rm } from 'node:fs/promises';
import { createInterface } from 'node:readline';
import { fileURLToPath } from 'node:url';

const shards = 4;
const cwd = fileURLToPath(new URL('.', import.meta.url));

/** Runs e2e. Starts each line of its output with the name, because several run at the same time. */
function e2e(name: string, args: string[], env: Record<string, string> = {}): Promise<number> {
  return new Promise((resolve, reject) => {
    const child = spawn('e2e', args, {
      cwd,
      env: { ...process.env, ...env },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    for (const stream of [child.stdout, child.stderr]) {
      createInterface({ input: stream }).on('line', (line) => console.log(`[${name}] ${line}`));
    }
    child.on('error', reject);
    child.on('close', (code) => resolve(code ?? 1));
  });
}

// Results of an earlier run must not pass for this one's.
await rm(`${cwd}.e2e`, { recursive: true, force: true });
await rm(`${cwd}.e2e-entra`, { recursive: true, force: true });

const directories = Array.from({ length: shards }, (_, index) => `.e2e/shards/${index + 1}`);
// Each downloads Chromium if it is missing. Playwright's lock makes the others wait for the first.
const codes = await Promise.all([
  ...directories.map((output, index) =>
    e2e(
      `${index + 1}/${shards}`,
      ['run', '--shard', `${index + 1}/${shards}`, '--output', output],
      {
        E2E_PARTIAL: '1',
      },
    ),
  ),
  e2e('entra', ['run', '--config', 'e2e.entra.config.ts']),
]);
// Also when tests failed, because the report shows which ones.
codes.push(await e2e('report', ['merge-reports', ...directories, '--output', '.e2e/report']));

// One set of screens for the pull request, with those of signing in at the end.
if (codes.every((code) => code === 0)) {
  const list = await readFile(`${cwd}.e2e-entra/screens/screens.md`, 'utf8');
  await cp(`${cwd}.e2e-entra/screens`, `${cwd}.e2e/screens`, {
    recursive: true,
    filter: (source) => !source.endsWith('.md'),
  });
  await appendFile(`${cwd}.e2e/screens/screens.md`, list);
}

process.exitCode = codes.find((code) => code !== 0) ?? 0;
