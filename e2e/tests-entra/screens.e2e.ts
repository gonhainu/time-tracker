import { copyFile, mkdir, rm, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import { button, signIn, test } from './fixtures.ts';

// Apart from the screens of tests/screens.e2e.ts, which can run at the same time. run-all.ts
// adds these to them.
const output = fileURLToPath(new URL('../.e2e-entra/screens/', import.meta.url));

test('captures the screens of signing in', async ({ app, browser, screen, services }) => {
  await browser.setViewport({ width: 1280, height: 1100 });
  await rm(output, { recursive: true, force: true });
  await mkdir(output, { recursive: true });
  const report: string[] = [];
  const capture = async (file: string, title: string) => {
    await copyFile(await app.screenshot(file), `${output}${file}.png`);
    report.push(`\n## ${title}\n\n![${title}](${file}.png)\n`);
  };

  await app.open('/login');
  await screen.getByRole('button', button).waitFor();
  await capture('sign-in', 'サインイン(Entra IDを設定したとき)');

  await services.database.query(
    "INSERT INTO members (name, can_enter_for_others) VALUES ('佐藤', true)",
  );
  await services.entra.answerWith({ user: { oid: 'sato', name: '佐藤' } });
  await signIn(app, screen);
  await screen.getByRole('alert').waitFor();
  await capture('sign-in-error', 'サインイン(同じ名前のメンバーがいるとき)');

  await services.entra.answerWith({ user: { oid: 'tanaka', name: '田中' } });
  await signIn(app, screen);
  await screen.getByRole('button', 'サインアウト').waitFor();
  await capture('signed-in', '工数入力(サインインした後)');

  await writeFile(`${output}screens.md`, report.join(''));
});
