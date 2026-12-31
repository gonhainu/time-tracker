import { readFile } from 'node:fs/promises';
import type { Browser } from '@e2e-dev/web';
import { expect, type Screen } from 'e2e';
import { logIn, test } from './fixtures.ts';

const accounting = '会計システム';
const payroll = '+給与システム';
const december = '/export?from=2026-12-01&to=2026-12-31';
const denied = 'このページを開く権限がありません。';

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

  test('shows the totals and what to check', async ({ app, screen }) => {
    await logIn(app, screen, '田中');
    await app.open(december);

    await expect(screen.getByRole('row')).toHaveText([
      'メンバー 工数',
      '=佐藤 2:15',
      '田中 24:00',
      '鈴木 0:00',
      '全体の合計 26:15',
    ]);
    await expect(screen.getByRole('listitem').filter({ hasText: ':' })).toHaveText([
      '記録が0分の人: 1人',
      '資産計上が未判定の工数: 0:45',
    ]);
  });

  test('opens the time of a member', async ({ app, browser, screen, services }) => {
    const [member] = await services.database.query("SELECT id FROM members WHERE name = '鈴木'");
    await logIn(app, screen, '田中');
    await app.open('/export?from=2026-11-01&to=2026-11-30');
    await screen.getByRole('link', '鈴木').tap();

    await expect(browser).toHaveURL(`/time?date=2026-11-01&member=${String(member?.id)}`);
  });

  // Names and notes that start like a formula get an apostrophe, and other values do not.
  test('downloads one row per entry', async ({ app, browser, screen }) => {
    await logIn(app, screen, '田中');
    await app.open(december);

    const { name, text } = await download(browser, screen, '明細のCSV');

    expect(name).toBe('time-entries_2026-12-01_2026-12-31.csv');
    expect(text).toBe(
      '\uFEFF作業日,メンバー,プロダクト,プロジェクト番号,プロジェクト,資産計上区分,分数,メモ\r\n' +
        `2026-12-01,'=佐藤,会計システム,1,月次締め,対象,90,"照合, ""再""\n確認"\r\n` +
        '2026-12-01,田中,会計システム,2,保守,対象外,1440,残=1\r\n' +
        "2026-12-31,'=佐藤,'+給与システム,3,'-移行,未判定,45,'=1+1\r\n",
    );
  });

  test('downloads the total of each member', async ({ app, browser, screen }) => {
    await logIn(app, screen, '田中');
    await app.open(december);

    const { name, text } = await download(browser, screen, '人ごとの合計のCSV');

    expect(name).toBe('member-totals_2026-12-01_2026-12-31.csv');
    // The same 1575 minutes as the entries.
    expect(text).toBe(
      '\uFEFFメンバー,開始日,終了日,分数\r\n' +
        "'=佐藤,2026-12-01,2026-12-31,135\r\n" +
        '田中,2026-12-01,2026-12-31,1440\r\n' +
        '鈴木,2026-12-01,2026-12-31,0\r\n',
    );
  });

  test('does not download another period than the one shown', async ({ app, screen }) => {
    await logIn(app, screen, '田中');
    await app.open(december);
    await screen.getByLabel('終了日').fill('2026-12-15');

    await expect(screen.getByText(/^期間を変えました。/)).toBeVisible();
    await expect(screen.getByRole('button', '明細のCSV')).toBeDisabled();
    await expect(screen.getByRole('button', '人ごとの合計のCSV')).toBeDisabled();
  });

  test('downloads the new period once it is shown', async ({ app, browser, screen }) => {
    await logIn(app, screen, '田中');
    await app.open(december);
    await screen.getByLabel('開始日').fill('2026-12-31');
    await screen.getByRole('button', '表示').tap();
    await screen.getByRole('heading', '2026-12-31 から 2026-12-31 までの合計').waitFor();

    const { text } = await download(browser, screen, '人ごとの合計のCSV');

    expect(text).toContain("'=佐藤,2026-12-31,2026-12-31,45\r\n");
  });

  test('explains an unusable period and offers no files', async ({ app, screen }) => {
    await logIn(app, screen, '田中');
    await app.open('/export?from=2026-12-31&to=2026-12-01');

    await expect(screen.getByRole('alert')).toHaveText(
      '終了日が開始日より前です。開始日以降の日付にしてください。',
    );
    await expect(screen.getByLabel('開始日')).toHaveValue('2026-12-31');
    await expect(screen.getByRole('button', '明細のCSV')).toHaveCount(0);
  });

  test('explains a failed download', async ({ app, browser, screen }) => {
    await logIn(app, screen, '田中');
    await app.open(december);
    await browser.route('**/export/entries?*', (route) => route.fulfill({ status: 500 }));
    await screen.getByRole('button', '明細のCSV').tap();

    await expect(screen.getByRole('alert')).toContainText('CSVを出力できませんでした。');
  });

  test('is only for people who can enter time for others', async ({ app, browser, screen }) => {
    await logIn(app, screen, '=佐藤');
    await app.open('/export');

    await expect(screen.getByText(denied)).toBeVisible();
    await expect(screen.getByRole('link', '集計と出力')).toHaveCount(0);
    expect(
      await browser.evaluate(async () => {
        const query = '?from=2026-12-01&to=2026-12-31';
        const paths = ['/export', '/export/entries', '/export/totals'];
        return Promise.all(paths.map(async (path) => (await fetch(path + query)).status));
      }),
    ).toEqual([403, 403, 403]);
  });
});
