import { copyFile, mkdir, rm, writeFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';
import type { Browser } from '@e2e-dev/web';
import type { App, Screen } from 'e2e';
import { logIn, test } from './fixtures.ts';

// CI attaches this directory to pull requests that change the screens.
const output = fileURLToPath(new URL('../.e2e/screens/', import.meta.url));

type Query = (sql: string) => Promise<unknown>;

type Shot = {
  /** The image's file name, without its extension. */
  file: string;
  /** The heading above the image. */
  title: string;
  path: string;
  /** Who opens it. The user of the screen before unless given. */
  user?: string;
  /** The width of the window, for a screen that changes when it is narrow. */
  width?: number;
  /** Brings the screen into the state to show, and waits for it. */
  prepare: (screen: Screen, query: Query) => Promise<void>;
};

const product = '会計システム';

/** Every screen, in the order that the report shows them. Add new screens here. */
const shots: Shot[] = [
  {
    file: 'login',
    title: '操作ユーザーの選択',
    path: '/login',
    prepare: (screen) => screen.getByRole('button', '佐藤').waitFor(),
  },
  {
    file: 'time',
    title: '工数入力',
    path: '/time?date=2026-12-02',
    user: '佐藤',
    prepare: (screen) => screen.getByText('代理入力: 田中').waitFor(),
  },
  {
    file: 'time-error',
    title: '工数入力(誤りがある行)',
    path: '/time?date=2026-12-02',
    prepare: async (screen) => {
      await screen.getByLabel('時間').nth(1).fill('1,5');
      await screen.getByLabel('時間').nth(1).press('Enter');
      await screen.getByText('記録できていません').waitFor();
    },
  },
  {
    file: 'time-search',
    title: '工数入力(行を追加)',
    path: '/time?date=2026-12-02',
    prepare: async (screen) => {
      await screen.getByLabel('行を追加').fill('システム');
      await screen.getByRole('option', /移行$/).waitFor();
    },
  },
  {
    file: 'time-leave',
    title: '工数入力(記録できない入力を残して移るとき)',
    path: '/time?date=2026-12-02',
    prepare: async (screen) => {
      await screen.getByLabel('時間').nth(1).fill('1,5');
      await screen.getByRole('link', 'プロダクト').tap();
      await screen.getByRole('dialog').waitFor();
    },
  },
  {
    file: 'time-narrow',
    title: '工数入力(狭い画面)',
    path: '/time?date=2026-12-02',
    width: 390,
    prepare: (screen) => screen.getByText('代理入力: 田中').waitFor(),
  },
  {
    file: 'time-proxy',
    title: '工数入力(代理入力)',
    path: '/time?date=2026-12-02',
    user: '田中',
    prepare: async (screen) => {
      await screen.getByLabel('対象者').selectOption('佐藤');
      await screen.getByText('代理入力: 田中').waitFor();
    },
  },
  {
    file: 'time-empty',
    title: '工数入力(プロジェクトを選ぶ前の行)',
    path: '/time?date=2026-12-02',
    prepare: (screen) => screen.getByLabel('プロジェクトを番号か名前で検索').waitFor(),
  },
  {
    file: 'export',
    title: '集計と出力',
    path: '/export?from=2026-12-01&to=2026-12-31',
    prepare: (screen) => screen.getByRole('button', '明細のCSV').waitFor(),
  },
  {
    file: 'export-changed',
    title: '集計と出力(期間を変えたとき)',
    path: '/export?from=2026-12-01&to=2026-12-31',
    prepare: async (screen) => {
      await screen.getByLabel('終了日').fill('2026-12-15');
      await screen.getByText(/^期間を変えました。/).waitFor();
    },
  },
  {
    file: 'export-narrow',
    title: '集計と出力(狭い画面)',
    path: '/export?from=2026-12-01&to=2026-12-31',
    width: 390,
    prepare: (screen) => screen.getByRole('button', '明細のCSV').waitFor(),
  },
  {
    file: 'export-denied',
    title: '集計と出力(権限がないとき)',
    path: '/export',
    user: '佐藤',
    prepare: (screen) => screen.getByText('このページを開く権限がありません。').waitFor(),
  },
  {
    file: 'projects',
    title: 'プロジェクト',
    path: '/projects',
    prepare: (screen) => screen.getByRole('cell', '2:15').waitFor(),
  },
  {
    file: 'projects-new',
    title: 'プロジェクト(登録)',
    path: '/projects',
    prepare: async (screen) => {
      await screen.getByRole('button', '登録する').tap();
      await screen.getByLabel('プロジェクト名').waitFor();
    },
  },
  {
    file: 'projects-edit',
    title: 'プロジェクト(工数があるプロジェクトの区分を変えるとき)',
    path: '/projects',
    prepare: async (screen) => {
      await screen
        .getByRole('row')
        .filter({ hasText: '月次締め' })
        .getByRole('button', '修正')
        .tap();
      await screen.getByLabel('資産計上').selectOption('対象外');
      await screen.getByText(/^このプロジェクトには/).waitFor();
    },
  },
  {
    file: 'projects-delete',
    title: 'プロジェクト(削除できないとき)',
    path: '/projects',
    prepare: async (screen) => {
      await screen
        .getByRole('row')
        .filter({ hasText: '月次締め' })
        .getByRole('button', '削除')
        .tap();
      await screen.getByRole('button', '削除する').tap();
      await screen.getByText(/削除できません。$/).waitFor();
    },
  },
  {
    file: 'projects-narrow',
    title: 'プロジェクト(狭い画面)',
    path: '/projects',
    width: 390,
    prepare: (screen) => screen.getByRole('cell', /2:15$/).waitFor(),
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
  // The last ones, because they change the data.
  {
    file: 'time-recorded',
    title: '工数入力(記録した値を変えた後)',
    path: '/time?date=2026-12-02',
    prepare: async (screen) => {
      await screen.getByLabel('時間').first().fill('1:00');
      await screen.getByLabel('時間').first().press('Enter');
      await screen.getByRole('button', '元に戻す').waitFor();
    },
  },
  {
    file: 'time-conflict',
    title: '工数入力(ほかの人が先に変えたとき、狭い画面)',
    path: '/time?date=2026-12-02',
    width: 390,
    prepare: async (screen, query) => {
      await query('UPDATE time_entries SET minutes = 75 WHERE minutes = 60');
      await screen.getByLabel('時間').first().fill('2:00');
      await screen.getByLabel('時間').first().press('Enter');
      await screen.getByRole('button', '相手の値を使う').waitFor();
    },
  },
  {
    file: 'time-deleted',
    title: '工数入力(削除した後)',
    path: '/time?date=2026-12-02',
    prepare: async (screen) => {
      await screen.getByRole('button', '削除').tap();
      await screen.getByRole('button', '元に戻す').waitFor();
    },
  },
  {
    file: 'time-deleted-narrow',
    title: '工数入力(削除した後、狭い画面)',
    path: '/time?date=2026-12-03',
    width: 390,
    prepare: async (screen) => {
      await screen.getByRole('button', '削除').tap();
      await screen.getByRole('button', '元に戻す').waitFor();
    },
  },
];

async function capture(
  { app, browser, screen, query }: { app: App; browser: Browser; screen: Screen; query: Query },
  { file, path, user, width = 1280, prepare }: Shot,
) {
  // Tall enough that no screen is cut off with this data.
  await browser.setViewport({ width, height: 1100 });
  if (user) {
    await logIn(app, screen, user);
  }
  await app.open(path);
  await prepare(screen, query);
  await copyFile(await app.screenshot(file), `${output}${file}.png`);
}

test('captures every screen', async ({ app, browser, screen, seed, services }) => {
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
      {
        member: '佐藤',
        product: '給与システム',
        project: '移行',
        date: '2026-12-03',
        minutes: 480,
      },
    ],
  });
  await rm(output, { recursive: true, force: true });
  await mkdir(output, { recursive: true });

  // Some shots leave unsaved input behind, which the browser asks about.
  await browser.onDialog('accept');
  const query: Query = (sql) => services.database.query(sql);
  for (const shot of shots) {
    await capture({ app, browser, screen, query }, shot);
  }

  // Written last, so an incomplete set is never published.
  const report = shots.map(
    ({ file, title, path }) => `## ${title} \`${path}\`\n\n![${title}](${file}.png)\n`,
  );
  await writeFile(`${output}screens.md`, report.join('\n'));
});
