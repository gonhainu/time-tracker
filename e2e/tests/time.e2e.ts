import { type App, expect, type Screen } from 'e2e';
import { test } from './fixtures.ts';

const product = '会計システム';
const closing = '月次締め';
const billing = '請求書発行';

/** The buttons in the last cell of every row. */
const actions = '修正 削除';

/** Makes a member the current user through the form that stands in for sign-in. */
async function useAs(app: App, screen: Screen, name: string) {
  await app.open('/time');
  await screen.getByLabel('操作中のユーザー(ログインの代わり)').selectOption(name);
  await screen.getByRole('button', '切り替える').tap();
  await screen.getByLabel('時間').waitFor();
}

type Entry = { date: string; project: string; time: string; note: string };

/** Fills in the form without submitting it. */
async function fillEntry(screen: Screen, { date, project, time, note }: Entry) {
  await screen.getByLabel('作業日').fill(date);
  await screen.getByLabel('プロジェクト').selectOption(`${product} / ${project}`);
  await screen.getByLabel('時間').fill(time);
  await screen.getByLabel('メモ').fill(note);
}

// By part of the text, because the note shares its cell with who entered the time.
const row = (screen: Screen, note: string) =>
  screen.getByRole('row').filter({ hasText: note });

test('is reachable from the home page', async ({ app, browser, screen }) => {
  await app.open('/');
  await screen.getByRole('link', '工数を入力').tap();

  await expect(browser).toHaveURL('/time');
  await expect(screen.getByRole('heading', '工数入力')).toBeVisible();
});

test.describe('time entry', () => {
  test.beforeEach(async ({ seed }) => {
    await seed({
      members: [{ name: '佐藤' }, { name: '鈴木' }],
      projects: [
        { product, name: closing },
        { product, name: billing },
      ],
    });
  });

  test('asks for the current user first', async ({ app, screen }) => {
    await app.open('/time');

    await expect(
      screen.getByText('操作中のユーザーを選ぶと、工数を入力できます。'),
    ).toBeVisible();
    await expect(screen.getByRole('button', '記録')).toBeHidden();
  });

  test('records time, newest work date first', async ({ app, browser, screen }) => {
    await useAs(app, screen, '佐藤');
    await fillEntry(screen, { date: '2026-12-02', project: closing, time: '1.5', note: '照合' });
    await screen.getByRole('button', '記録').tap();
    await row(screen, '照合').waitFor();
    // Cleared for the next entry, unlike the date and the project.
    await expect(screen.getByLabel('時間')).toHaveValue('');
    await expect(screen.getByLabel('メモ')).toHaveValue('');
    await fillEntry(screen, { date: '2026-12-01', project: billing, time: '0:45', note: '送付' });
    await screen.getByRole('button', '記録').tap();
    await row(screen, '送付').waitFor();

    await browser.reload();

    await expect(screen.getByRole('cell')).toHaveText([
      ...['2026-12-02', product, closing, '1:30', '照合', actions],
      ...['2026-12-01', product, billing, '0:45', '送付', actions],
    ]);
  });

  test('shows only the time of the current user', async ({ app, screen, seed }) => {
    const entry = { product, project: closing, date: '2026-12-01', minutes: 60 };
    await seed({
      entries: [
        { ...entry, member: '佐藤', note: '佐藤の作業' },
        { ...entry, member: '鈴木', note: '鈴木の作業' },
      ],
    });

    await useAs(app, screen, '鈴木');

    await expect(row(screen, '鈴木の作業')).toBeVisible();
    await expect(row(screen, '佐藤の作業')).toHaveCount(0);
  });

  test('rejects an unusable time and keeps the input', async ({ app, services, screen }) => {
    await useAs(app, screen, '佐藤');
    await fillEntry(screen, { date: '2026-12-01', project: closing, time: '1,5', note: '照合' });
    await screen.getByRole('button', '記録').tap();

    await expect(screen.getByRole('alert')).toHaveText(
      '時間は「1:30」または「1.5」の形で、24時間以内で入力してください。',
    );
    await expect(screen.getByLabel('時間')).toHaveValue('1,5');
    expect(await services.database.query('SELECT id FROM time_entries')).toEqual([]);
  });

  // These act on the second entry and check that the first is unchanged, so changing the
  // wrong row fails.
  test.describe('with recorded entries', () => {
    const kept = ['2026-12-02', product, closing, '1:00', '照合', actions];

    test.beforeEach(async ({ app, screen, seed }) => {
      const entry = { member: '佐藤', product, project: closing };
      await seed({
        entries: [
          { ...entry, date: '2026-12-02', minutes: 60, note: '照合' },
          { ...entry, date: '2026-12-01', minutes: 90, note: '送付' },
        ],
      });
      await useAs(app, screen, '佐藤');
    });

    test('changes an entry', async ({ browser, screen }) => {
      await row(screen, '送付').getByRole('button', '修正').tap();
      await screen.getByRole('button', '修正を保存').waitFor();
      await fillEntry(screen, {
        date: '2026-11-30',
        project: billing,
        time: '2:15',
        note: '再送付',
      });
      await screen.getByRole('button', '修正を保存').tap();
      await row(screen, '再送付').waitFor();

      await browser.reload();

      await expect(screen.getByRole('cell')).toHaveText([
        ...kept,
        ...['2026-11-30', product, billing, '2:15', '再送付', actions],
      ]);
    });

    test('deletes an entry', async ({ browser, screen }) => {
      await row(screen, '送付').getByRole('button', '削除').tap();
      await row(screen, '送付').waitFor({ state: 'hidden' });

      await browser.reload();

      await expect(screen.getByRole('cell')).toHaveText(kept);
    });
  });
});

test.describe('time entry for others', () => {
  const denied = 'この人の工数を入力する権限がありません。';
  const entry = { product, project: closing, date: '2026-12-01', minutes: 60 };

  test.beforeEach(async ({ seed }) => {
    await seed({
      members: [{ name: '佐藤' }, { name: '鈴木' }, { name: '田中', canEnterForOthers: true }],
      projects: [{ product, name: closing }],
    });
  });

  test('is not offered without permission', async ({ app, screen }) => {
    await useAs(app, screen, '佐藤');

    await expect(screen.getByRole('button', '記録')).toBeVisible();
    await expect(screen.getByLabel('対象者')).toHaveCount(0);
  });

  test('records for the chosen member and names who entered it', async ({ app, screen }) => {
    await useAs(app, screen, '田中');
    await screen.getByLabel('対象者').selectOption('佐藤');
    await fillEntry(screen, { date: '2026-12-01', project: closing, time: '1', note: '照合' });
    await screen.getByRole('button', '記録').tap();
    await row(screen, '照合').waitFor();

    await useAs(app, screen, '佐藤');

    await expect(screen.getByRole('cell')).toHaveText([
      ...['2026-12-01', product, closing, '1:00', /^照合\s*代理入力: 田中$/, actions],
    ]);
  });

  test('stops naming them once the member changes the entry', async ({ app, screen, seed }) => {
    await seed({ entries: [{ ...entry, member: '佐藤', enteredBy: '田中', note: '照合' }] });
    await useAs(app, screen, '佐藤');
    await screen.getByText('代理入力: 田中').waitFor();

    await row(screen, '照合').getByRole('button', '修正').tap();
    await screen.getByRole('button', '修正を保存').waitFor();
    await screen.getByLabel('時間').fill('2');
    await screen.getByRole('button', '修正を保存').tap();

    await expect(screen.getByRole('cell')).toHaveText([
      ...['2026-12-01', product, closing, '2:00', '照合', actions],
    ]);
  });

  // The page still offers what the user could do when it was opened, so these reach the
  // checks on the server.
  test.describe('after losing permission', () => {
    test.beforeEach(async ({ app, screen, seed, services }) => {
      await seed({ entries: [{ ...entry, member: '佐藤', note: '照合' }] });
      await useAs(app, screen, '田中');
      await screen.getByLabel('対象者').selectOption('佐藤');
      await row(screen, '照合').waitFor();
      await services.database.query('UPDATE members SET can_enter_for_others = false');
    });

    test('cannot record for others', async ({ screen, services }) => {
      await fillEntry(screen, { date: '2026-12-02', project: closing, time: '3', note: '送付' });
      await screen.getByRole('button', '記録').tap();

      await expect(screen.getByRole('alert')).toHaveText(denied);
      expect(await services.database.query('SELECT note FROM time_entries')).toEqual([
        { note: '照合' },
      ]);
    });

    test('cannot delete the time of others', async ({ screen, services }) => {
      await row(screen, '照合').getByRole('button', '削除').tap();

      await expect(screen.getByRole('alert')).toHaveText(denied);
      expect(await services.database.query('SELECT note FROM time_entries')).toEqual([
        { note: '照合' },
      ]);
    });
  });
});
