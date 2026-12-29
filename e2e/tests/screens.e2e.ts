import { copyFile, mkdir, rm, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import type { App, Screen } from 'e2e';
import { test } from './fixtures.ts';

// CI attaches this directory to pull requests that change the screens.
const output = fileURLToPath(new URL('../.e2e/screens/', import.meta.url));

type Shot = {
  /** The image's file name, without its extension. */
  file: string;
  /** The heading above the image. */
  title: string;
  path: string;
  /** Brings the screen into the state to show, and waits for it. */
  prepare: (screen: Screen) => Promise<void>;
};

const product = '会計システム';

/** Every screen, in the order that the report shows them. Add new screens here. */
const shots: Shot[] = [
  {
    file: 'home',
    title: 'ホーム',
    path: '/',
    prepare: (screen) => screen.getByText('工数管理').waitFor(),
  },
  {
    file: 'time',
    title: '工数入力',
    path: '/time',
    prepare: async (screen) => {
      await choose(screen, '佐藤');
      await screen.getByRole('cell', '1:30').waitFor();
    },
  },
  {
    file: 'time-proxy',
    title: '工数入力(代理入力)',
    path: '/time',
    prepare: async (screen) => {
      await choose(screen, '田中');
      await screen.getByLabel('対象者').selectOption('佐藤');
      await screen.getByText('代理入力: 田中').waitFor();
    },
  },
  {
    file: 'projects',
    title: 'プロジェクト',
    path: '/projects',
    prepare: (screen) => screen.getByRole('cell', '2:15').waitFor(),
  },
  {
    file: 'products',
    title: 'プロダクト',
    path: '/products',
    prepare: (screen) => screen.getByRole('cell', product).waitFor(),
  },
  {
    file: 'members',
    title: 'メンバー',
    path: '/members',
    prepare: (screen) => screen.getByRole('cell', '佐藤').waitFor(),
  },
  {
    file: 'export-not-permitted',
    title: 'CSV出力(権限なし)',
    path: '/time',
    prepare: async (screen) => {
      await choose(screen, '佐藤');
      await screen.getByRole('link', 'CSV出力').tap();
      await screen.getByText('CSVを出力する権限がありません。').waitFor();
    },
  },
  {
    file: 'export',
    title: 'CSV出力',
    path: '/time',
    prepare: async (screen) => {
      await choose(screen, '田中');
      await screen.getByRole('link', 'CSV出力').tap();
      await screen.getByLabel('開始日').fill('2026-12-01');
      await screen.getByLabel('終了日').fill('2026-12-31');
    },
  },
  {
    file: 'export-error',
    title: 'CSV出力(期間の誤り)',
    path: '/export?from=2026-12-31&to=2026-12-01',
    prepare: (screen) => screen.getByRole('alert').waitFor(),
  },
];

async function choose(screen: Screen, name: string) {
  await screen.getByLabel('操作中のユーザー(ログインの代わり)').selectOption(name);
  await screen.getByRole('button', '切り替える').tap();
  await screen.getByLabel('時間').waitFor();
}

async function capture(app: App, screen: Screen, { file, path, prepare }: Shot) {
  await app.open(path);
  await prepare(screen);
  await copyFile(await app.screenshot(file), `${output}${file}.png`);
}

test('captures every screen', async ({ app, browser, screen, seed }) => {
  await seed({
    members: [{ name: '佐藤' }, { name: '田中', canEnterForOthers: true }],
    projects: [
      { product, name: '月次締め', capitalized: true },
      { product, name: '請求書発行', capitalized: false },
      { product: '給与システム', name: '移行' },
    ],
    entries: [
      {
        member: '佐藤',
        product,
        project: '月次締め',
        date: '2026-12-01',
        minutes: 90,
        note: '照合',
      },
      {
        member: '佐藤',
        enteredBy: '田中',
        product,
        project: '月次締め',
        date: '2026-12-02',
        minutes: 45,
        note: '送付',
      },
    ],
  });
  await rm(output, { recursive: true, force: true });
  await mkdir(output, { recursive: true });
  // Tall enough that no screen is cut off with this data.
  await browser.setViewport({ width: 1280, height: 1100 });

  for (const shot of shots) {
    await capture(app, screen, shot);
  }

  // Written last, so an incomplete set is never published.
  const report = shots.map(
    ({ file, title, path }) => `## ${title} \`${path}\`\n\n![${title}](${file}.png)\n`,
  );
  await writeFile(`${output}screens.md`, report.join('\n'));
});
