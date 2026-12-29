import { readFile } from 'node:fs/promises';
import type { Browser } from '@e2e-dev/web';
import { type App, expect, type Screen } from 'e2e';
import { test } from './fixtures.ts';

const accounting = '会計システム';
const payroll = '+給与システム';

/** Opens the page as a member, with the period filled in. */
async function openExport(app: App, screen: Screen, name: string, from: string, to: string) {
  await app.open('/time');
  await screen.getByLabel('操作中のユーザー(ログインの代わり)').selectOption(name);
  await screen.getByRole('button', '切り替える').tap();
  await screen.getByLabel('時間').waitFor();
  await screen.getByRole('link', 'CSV出力').tap();
  await screen.getByLabel('開始日').fill(from);
  await screen.getByLabel('終了日').fill(to);
}

/** Presses a download button and returns the file's name and text. */
async function download(browser: Browser, screen: Screen, button: string) {
  const file = await browser.waitForDownload(() => screen.getByRole('button', button).tap());
  return { name: file.suggestedFilename, text: await readFile(file.absolutePath, 'utf8') };
}

test.describe('export', () => {
  test.beforeEach(async ({ seed }) => {
    const closing = { product: accounting, project: '月次締め' };
    const migration = { product: payroll, project: '-移行' };
    await seed({
      members: [{ name: '=佐藤' }, { name: '田中', canEnterForOthers: true }, { name: '鈴木' }],
      projects: [
        { product: accounting, name: '月次締め', capitalized: true },
        { product: accounting, name: '保守', capitalized: false },
        { product: payroll, name: '-移行' },
      ],
      entries: [
        // The days just outside the period, then its first and last.
        { ...closing, member: '=佐藤', date: '2026-11-30', minutes: 1 },
        { ...closing, member: '=佐藤', date: '2027-01-01', minutes: 2 },
        { ...migration, member: '=佐藤', date: '2026-12-31', minutes: 45, note: '=1+1' },
        { ...closing, member: '=佐藤', date: '2026-12-01', minutes: 90, note: '照合, "再"\n確認' },
        {
          product: accounting,
          project: '保守',
          member: '田中',
          date: '2026-12-01',
          minutes: 1440,
          note: '残=1',
        },
        // Outside the period only, so this member's total is 0.
        { ...closing, member: '鈴木', date: '2026-11-30', minutes: 60 },
      ],
    });
  });

  // Names and notes that start like a formula get an apostrophe, and other values do not.
  // The seed skips product 2, because inserting a product again uses up an id.
  test('downloads one row per entry', async ({ app, browser, screen }) => {
    await openExport(app, screen, '田中', '2026-12-01', '2026-12-31');

    const { name, text } = await download(browser, screen, '明細を出力');

    expect(name).toBe('time-entries_2026-12-01_2026-12-31.csv');
    expect(text).toBe(
      '\uFEFF記録ID,作業日,メンバーID,メンバー,プロダクトID,プロダクト,プロジェクトID,プロジェクト,資産計上,分,メモ\r\n' +
        `4,2026-12-01,1,'=佐藤,1,会計システム,1,月次締め,対象,90,"照合, ""再""\n確認"\r\n` +
        '5,2026-12-01,2,田中,1,会計システム,2,保守,対象外,1440,残=1\r\n' +
        "3,2026-12-31,1,'=佐藤,3,'+給与システム,3,'-移行,未判定,45,'=1+1\r\n",
    );
  });

  test('downloads the total of each member', async ({ app, browser, screen }) => {
    await openExport(app, screen, '田中', '2026-12-01', '2026-12-31');

    const { name, text } = await download(browser, screen, '人ごとの合計を出力');

    expect(name).toBe('member-totals_2026-12-01_2026-12-31.csv');
    // The same 1575 minutes as the entries.
    expect(text).toBe(
      '\uFEFFメンバーID,メンバー,開始日,終了日,分\r\n' +
        "1,'=佐藤,2026-12-01,2026-12-31,135\r\n" +
        '2,田中,2026-12-01,2026-12-31,1440\r\n' +
        '3,鈴木,2026-12-01,2026-12-31,0\r\n',
    );
  });

  test('explains an unusable period', async ({ app, browser, screen }) => {
    await openExport(app, screen, '田中', '2026-12-31', '2026-12-01');
    await screen.getByRole('button', '明細を出力').tap();

    await expect(screen.getByRole('alert')).toHaveText('開始日は終了日以前の日付にしてください。');
    await expect(screen.getByLabel('開始日')).toHaveValue('2026-12-31');

    // Correcting it on the page that shows the error works.
    await screen.getByLabel('終了日').fill('2026-12-31');
    const { text } = await download(browser, screen, '人ごとの合計を出力');
    expect(text).toContain("1,'=佐藤,2026-12-31,2026-12-31,45\r\n");
  });

  test('is only for people who can enter time for others', async ({ app, browser, screen }) => {
    const statuses = () =>
      browser.evaluate(async () => {
        const query = '?from=2026-12-01&to=2026-12-31';
        const paths = ['/export/entries', '/export/totals'];
        return Promise.all(paths.map(async (path) => (await fetch(path + query)).status));
      });

    await app.open('/export');
    await expect(
      screen.getByText('「工数入力」で操作中のユーザーを選ぶと、出力できます。'),
    ).toBeVisible();
    expect(await statuses()).toEqual([403, 403]);

    await app.open('/time');
    await screen.getByLabel('操作中のユーザー(ログインの代わり)').selectOption('=佐藤');
    await screen.getByRole('button', '切り替える').tap();
    await screen.getByLabel('時間').waitFor();
    await screen.getByRole('link', 'CSV出力').tap();

    await expect(screen.getByText('CSVを出力する権限がありません。')).toBeVisible();
    await expect(screen.getByRole('button', '明細を出力')).toBeHidden();
    expect(await statuses()).toEqual([403, 403]);
  });
});
