/**
 * Runs every test, several at a time, and merges the results into one report.
 *
 * Every test empties the database, so one application cannot serve two tests at once, and e2e
 * starts one application for all workers of a run. Each shard is a run of its own instead,
 * which brings its own database and application.
 */
import { spawn } from 'node:child_process';
import { appendFile, cp, readFile, rm } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const shards = 4;
const cwd = fileURLToPath(new URL('.', import.meta.url));

/** Runs e2e and prints its output in one piece, because several run at the same time. */
function e2e(args: string[], env: Record<string, string> = {}): Promise<number> {
  return new Promise((resolve, reject) => {
    const child = spawn('e2e', args, {
      cwd,
      env: { ...process.env, ...env },
      stdio: ['ignore', 'pipe', 'pipe'],
    });
    const output: Buffer[] = [];
    child.stdout.on('data', (chunk: Buffer) => output.push(chunk));
    child.stderr.on('data', (chunk: Buffer) => output.push(chunk));
    child.on('error', reject);
    child.on('close', (code) => {
      process.stdout.write(Buffer.concat(output));
      resolve(code ?? 1);
    });
  });
}

// Results of an earlier run must not pass for this one's.
await rm(`${cwd}.e2e`, { recursive: true, force: true });
await rm(`${cwd}.e2e-entra`, { recursive: true, force: true });

const directories = Array.from({ length: shards }, (_, index) => `.e2e/shards/${index + 1}`);
const codes = await Promise.all([
  ...directories.map((output, index) =>
    e2e(['run', '--shard', `${index + 1}/${shards}`, '--output', output], {
      E2E_PARTIAL: '1',
    }),
  ),
  e2e(['run', '--config', 'e2e.entra.config.ts']),
]);
// Also when tests failed, because the report shows which ones.
codes.push(await e2e(['merge-reports', ...directories, '--output', '.e2e/report']));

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
