import { expect, type Screen } from 'e2e';
import { logIn, test } from './fixtures.ts';

const product = '会計システム';
const closing = '月次締め';
const billing = '請求書発行';

const sheet = (screen: Screen) => screen.getByRole('table', /^\d+月\d+日/);
const calendar = (screen: Screen) => screen.getByRole('table', /^\d+年\d+月$/);

/** The rows of the day's table for a project, in the order shown. */
const rowsOf = (screen: Screen, project: string) =>
  sheet(screen).getByRole('row').filter({ hasText: project });

const addRow = (screen: Screen) => screen.getByLabel('行を追加');
const save = (screen: Screen) => screen.getByRole('button', '保存');

const entry = { member: '佐藤', product, project: closing, date: '2026-12-01', minutes: 60 };

/** The offer in the place of a deleted entry. */
const undo = (screen: Screen) => screen.getByRole('button', '元に戻す');

const firstDay = (screen: Screen) => calendar(screen).getByRole('link', /^12月1日\(火\)/);

test.describe('time sheet', () => {
  test.beforeEach(async ({ seed }) => {
    await seed({
      members: [{ name: '佐藤' }, { name: '鈴木' }],
      projects: [
        { product, name: closing },
        { product, name: billing },
      ],
    });
  });

  test('starts with today', async ({ app, screen }) => {
    await logIn(app, screen, '佐藤');

    const today = new Intl.DateTimeFormat('ja-JP', {
      timeZone: 'Asia/Tokyo',
      month: 'long',
      day: 'numeric',
      weekday: 'short',
    }).format(new Date());
    await expect(screen.getByRole('heading', today)).toBeVisible();
  });

  test('saves the filled rows together and updates the calendar', async ({
    app,
    screen,
    seed,
    services,
  }) => {
    await seed({
      entries: [entry, { ...entry, project: billing, date: '2026-12-02', minutes: 90 }],
    });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-03');
    await rowsOf(screen, closing).getByLabel('時間').fill('1.5');
    await rowsOf(screen, closing).getByLabel('メモ').fill('照合');
    await rowsOf(screen, billing).getByLabel('時間').fill('0:45');
    await save(screen).tap();
    await screen.getByText('保存しました。').waitFor();

    await expect(calendar(screen).getByRole('row').filter({ hasText: closing })).toContainText(
      '2:30',
    );
    await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('1:30');
    expect(
      await services.database.query(
        "SELECT minutes, note FROM time_entries WHERE work_date = '2026-12-03' ORDER BY minutes",
      ),
    ).toEqual([
      { minutes: '45', note: '' },
      { minutes: '90', note: '照合' },
    ]);
  });

  test('moves through times and notes with Tab', async ({ app, screen, seed }) => {
    await seed({ entries: [entry, { ...entry, project: billing }] });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-03');
    // The latest project comes first.
    await rowsOf(screen, billing).getByLabel('時間').press('Tab');
    await rowsOf(screen, billing).getByLabel('メモ').press('Tab');

    await expect(rowsOf(screen, closing).getByLabel('時間')).toBeFocused();
  });

  test('offers the projects of the member without copying their values', async ({
    app,
    screen,
    seed,
  }) => {
    await seed({
      entries: [
        { ...entry, note: '照合' },
        { ...entry, member: '鈴木', project: billing },
      ],
    });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-03');

    await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('');
    await expect(rowsOf(screen, closing).getByLabel('メモ')).toHaveValue('');
    await expect(rowsOf(screen, billing)).toHaveCount(0);
  });

  test('adds a row by the exact number with Enter alone', async ({ app, screen, services }) => {
    const [project] = await services.database.query('SELECT id FROM projects WHERE name = $1', [
      billing,
    ]);
    const fullWidth = String(project?.id).replace(/\d/g, (digit) =>
      String.fromCharCode(digit.charCodeAt(0) + 0xfee0),
    );
    await logIn(app, screen, '佐藤');
    await addRow(screen).fill(fullWidth);
    await addRow(screen).press('Enter');

    await expect(rowsOf(screen, billing).getByLabel('時間')).toBeFocused();
    await expect(addRow(screen)).toHaveValue('');
  });

  test('chooses among projects found by name with the arrow keys', async ({ app, screen }) => {
    await logIn(app, screen, '佐藤');
    await addRow(screen).fill('会計');
    await screen.getByRole('option', new RegExp(billing)).waitFor();
    await addRow(screen).press('ArrowDown');
    await addRow(screen).press('ArrowDown');
    await addRow(screen).press('Enter');

    // In code point order, 月次締め comes before 請求書発行.
    await expect(rowsOf(screen, billing).getByLabel('時間')).toBeFocused();
  });

  test('says that no project was found and keeps the text', async ({ app, screen }) => {
    await logIn(app, screen, '佐藤');
    await addRow(screen).fill('在庫');
    await addRow(screen).press('Enter');

    await expect(screen.getByText('該当するプロジェクトがありません。')).toBeVisible();
    await expect(addRow(screen)).toHaveValue('在庫');
  });

  test('records the same project twice', async ({ app, screen, seed, services }) => {
    await seed({ entries: [{ ...entry, note: '照合' }] });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-01');
    await rowsOf(screen, closing).getByRole('button', '＋行').tap();
    // The second row, just below the first.
    await rowsOf(screen, closing).nth(1).getByLabel('時間').fill('0:30');
    await save(screen).tap();
    await screen.getByText('保存しました。').waitFor();

    await expect(calendar(screen).getByRole('row').filter({ hasText: closing })).toContainText(
      '1:30',
    );
    expect(
      await services.database.query('SELECT minutes, note FROM time_entries ORDER BY id'),
    ).toEqual([
      { minutes: '60', note: '照合' },
      { minutes: '30', note: '' },
    ]);
  });

  test('saves no row if one is wrong, and keeps the input', async ({
    app,
    screen,
    seed,
    services,
  }) => {
    await seed({ entries: [entry, { ...entry, project: billing }] });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-03');
    await rowsOf(screen, billing).getByLabel('時間').fill('1:00');
    await rowsOf(screen, closing).getByLabel('時間').fill('1,5');
    await save(screen).tap();
    await screen.getByText('1行に誤りがあるため、どの行も保存していません。').waitFor();

    await expect(
      screen.getByText('時間は「1:30」または「1.5」の形で、24時間以内で入力してください。'),
    ).toBeVisible();
    await expect(rowsOf(screen, closing).getByLabel('時間')).toBeFocused();
    await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('1,5');
    await expect(rowsOf(screen, billing).getByLabel('時間')).toHaveValue('1:00');
    expect(await services.database.query('SELECT minutes FROM time_entries')).toHaveLength(2);
  });

  test('keeps an entry whose time was only emptied', async ({ app, screen, seed, services }) => {
    await seed({ entries: [entry] });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-01');
    await rowsOf(screen, closing).getByLabel('時間').fill('');
    await save(screen).tap();

    await expect(screen.getByText(/^時間を空にしても記録は消えません。/)).toBeVisible();
    expect(await services.database.query('SELECT minutes FROM time_entries')).toEqual([
      { minutes: '60' },
    ]);
  });

  test('keeps the input when the server fails', async ({ app, browser, screen, seed }) => {
    await seed({ entries: [entry] });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-03');
    await browser.route('**/time/save', (route) => route.fulfill({ status: 500 }));
    await rowsOf(screen, closing).getByLabel('時間').fill('2');
    await save(screen).tap();

    await expect(screen.getByRole('alert')).toContainText('保存できませんでした。');
    await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('2');
  });

  // These act on the second entry and check that the first is unchanged.
  test.describe('with two entries on a day', () => {
    test.beforeEach(async ({ app, screen, seed }) => {
      await seed({
        entries: [
          { ...entry, note: '照合' },
          { ...entry, project: billing, minutes: 90, note: '送付' },
        ],
      });
      await logIn(app, screen, '佐藤');
      await app.open('/time?date=2026-12-01');
    });

    test('deletes an entry at once', async ({ screen, services }) => {
      await rowsOf(screen, billing).getByRole('button', '削除').tap();
      await undo(screen).waitFor();

      await expect(undo(screen)).toBeFocused();
      await expect(calendar(screen).getByRole('row').filter({ hasText: billing })).toHaveCount(0);
      expect(await services.database.query('SELECT note FROM time_entries')).toEqual([
        { note: '照合' },
      ]);
    });

    test('restores a deleted entry', async ({ screen, services }) => {
      await rowsOf(screen, billing).getByRole('button', '削除').tap();
      await undo(screen).tap();
      await screen.getByText('元に戻しました。').waitFor();

      await expect(undo(screen)).toHaveCount(0);
      await expect(rowsOf(screen, billing).getByLabel('時間')).toHaveValue('1:30');
      await expect(rowsOf(screen, billing).getByRole('button', '削除')).toBeVisible();
      expect(
        await services.database.query('SELECT minutes, note FROM time_entries ORDER BY id'),
      ).toEqual([
        { minutes: '60', note: '照合' },
        { minutes: '90', note: '送付' },
      ]);
    });

    test('still offers to restore an entry after saving', async ({ screen }) => {
      await rowsOf(screen, billing).getByRole('button', '削除').tap();
      await undo(screen).waitFor();
      await rowsOf(screen, closing).getByLabel('時間').fill('3');
      await save(screen).tap();
      await screen.getByText('保存しました。').waitFor();

      await expect(undo(screen)).toBeVisible();
    });

    test('keeps unsaved rows when another is deleted and restored', async ({ screen }) => {
      await rowsOf(screen, closing).getByLabel('時間').fill('3');
      await rowsOf(screen, billing).getByRole('button', '削除').tap();
      await undo(screen).tap();
      await screen.getByText('元に戻しました。').waitFor();

      await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('3');
    });

    test('does not delete what someone else changed', async ({ screen, services }) => {
      const { query } = services.database;
      await query("UPDATE time_entries SET minutes = 75 WHERE note = '送付'");
      await rowsOf(screen, billing).getByRole('button', '削除').tap();

      await expect(screen.getByText(/いまの値は 1:15「送付」 です。/)).toBeVisible();
      expect(await query('SELECT minutes FROM time_entries ORDER BY id')).toEqual([
        { minutes: '60' },
        { minutes: '75' },
      ]);
    });

    test('takes back all changes', async ({ screen, services }) => {
      const revert = screen.getByRole('button', '変更を取り消す');
      await rowsOf(screen, billing).getByRole('button', '＋行').tap();
      await rowsOf(screen, billing).nth(1).getByLabel('時間').fill('0:30');
      await rowsOf(screen, closing).getByLabel('時間').fill('3');
      await rowsOf(screen, closing).getByLabel('メモ').fill('書きかけ');
      await revert.tap();
      await screen.getByText('変更を取り消しました。').waitFor();

      await expect(revert).toBeHidden();
      await expect(rowsOf(screen, billing)).toHaveCount(1);
      await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('1:00');
      await expect(rowsOf(screen, closing).getByLabel('メモ')).toHaveValue('照合');
      expect(await services.database.query('SELECT id FROM time_entries')).toHaveLength(2);
    });

    test('saves only the changed row', async ({ screen, services }) => {
      const { query } = services.database;
      // Someone else changes the row that stays untouched here.
      await query("UPDATE time_entries SET minutes = 75 WHERE note = '照合'");
      await rowsOf(screen, billing).getByLabel('時間').fill('2');
      await save(screen).tap();
      await screen.getByText('保存しました。').waitFor();

      expect(await query('SELECT minutes FROM time_entries ORDER BY id')).toEqual([
        { minutes: '75' },
        { minutes: '120' },
      ]);
    });

    test('does not overwrite what someone else changed', async ({ screen, services }) => {
      const { query } = services.database;
      await query("UPDATE time_entries SET minutes = 75 WHERE note = '送付'");
      await rowsOf(screen, billing).getByLabel('時間').fill('2');
      await save(screen).tap();

      await expect(
        screen.getByText(/いまの値は 1:15「送付」 です。もう一度操作すると、佐藤の変更は失われ/),
      ).toBeVisible();
      await expect(rowsOf(screen, billing).getByLabel('時間')).toHaveValue('2');
      expect(await query('SELECT minutes FROM time_entries ORDER BY id')).toEqual([
        { minutes: '60' },
        { minutes: '75' },
      ]);
    });

    test('overwrites it when saved again', async ({ screen, services }) => {
      const { query } = services.database;
      await query("UPDATE time_entries SET minutes = 75 WHERE note = '送付'");
      await rowsOf(screen, billing).getByLabel('時間').fill('2');
      await save(screen).tap();
      await screen.getByText(/いまの値は/).waitFor();
      await save(screen).tap();
      await screen.getByText('保存しました。').waitFor();

      expect(await query('SELECT minutes FROM time_entries ORDER BY id')).toEqual([
        { minutes: '60' },
        { minutes: '120' },
      ]);
    });
  });

  test.describe('calendar', () => {
    test.beforeEach(async ({ app, screen, seed }) => {
      await seed({ entries: [entry, { ...entry, date: '2026-11-30', project: billing }] });
      await logIn(app, screen, '佐藤');
      await app.open('/time?date=2026-12-02');
    });

    test('shows only the projects with time in the month', async ({ screen }) => {
      await expect(calendar(screen).getByRole('rowheader')).toHaveText([
        '日ごとの合計',
        `${product} / ${closing}`,
      ]);
    });

    test('switches the table to the chosen day', async ({ browser, screen }) => {
      await calendar(screen)
        .getByRole('link', /^12月1日\(火\)/)
        .tap();

      await expect(browser).toHaveURL('/time?date=2026-12-01');
      await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('1:00');
    });

    test('selects the first day of another month', async ({ browser, screen }) => {
      await screen.getByRole('link', '前の月').tap();

      await expect(browser).toHaveURL('/time?date=2026-11-01');
      await expect(screen.getByRole('heading', '11月1日(日)')).toBeVisible();
    });

    test('drops a date that does not exist', async ({ app, browser }) => {
      await app.open('/time?date=2026-02-30');

      await expect(browser).toHaveURL('/time');
    });
  });

  test.describe('leaving with changes', () => {
    const minutes = 'SELECT minutes FROM time_entries ORDER BY id';

    test.beforeEach(async ({ app, screen, seed }) => {
      await seed({ entries: [entry] });
      await logIn(app, screen, '佐藤');
      await app.open('/time?date=2026-12-03');
      await rowsOf(screen, closing).getByLabel('時間').fill('2');
    });

    test('saves them for another day', async ({ browser, screen, services }) => {
      await firstDay(screen).tap();

      await expect(browser).toHaveURL('/time?date=2026-12-01');
      await expect(screen.getByText('12月3日(木)の変更を保存しました。')).toBeVisible();
      expect(await services.database.query(minutes)).toEqual([
        { minutes: '60' },
        { minutes: '120' },
      ]);
    });

    test('loses them for another page after asking', async ({ browser, screen, services }) => {
      await screen.getByRole('link', 'プロダクト').tap();
      // The browser's own warning would fail this step.
      await screen.getByRole('dialog').getByRole('button', '移る').tap();

      await expect(browser).toHaveURL('/products');
      expect(await services.database.query(minutes)).toEqual([{ minutes: '60' }]);
    });

    test('keeps them when staying', async ({ browser, screen, services }) => {
      await screen.getByRole('link', '切り替える').tap();
      await screen.getByRole('dialog').getByRole('button', '移らない').tap();

      await expect(screen.getByRole('dialog')).toHaveCount(0);
      await expect(browser).toHaveURL('/time?date=2026-12-03');
      await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('2');
      expect(await services.database.query(minutes)).toEqual([{ minutes: '60' }]);

      // It can still be left in either way.
      await firstDay(screen).tap();
      await expect(browser).toHaveURL('/time?date=2026-12-01');
      expect(await services.database.query(minutes)).toHaveLength(2);
    });

    test('goes to another page without asking if nothing changed', async ({ browser, screen }) => {
      await screen.getByRole('button', '変更を取り消す').tap();
      await screen.getByRole('link', 'プロダクト').tap();

      await expect(browser).toHaveURL('/products');
    });

    test('saves them once when pressed twice', async ({ browser, services }) => {
      await browser.evaluate(() => {
        const [first, second] = ['2026-12-01', '2026-12-02'].map((day) =>
          document.querySelector<HTMLElement>(`#calendar a[data-day="${day}"]`),
        );
        first?.click();
        second?.click();
        return null;
      });

      // The last choice counts.
      await expect(browser).toHaveURL('/time?date=2026-12-02');
      expect(await services.database.query(minutes)).toEqual([
        { minutes: '60' },
        { minutes: '120' },
      ]);
    });

    test('stays if they cannot be saved', async ({ browser, screen, services }) => {
      await rowsOf(screen, closing).getByLabel('時間').fill('1,5');
      await firstDay(screen).tap();

      await expect(screen.getByText(/ページは移っていません。/)).toBeVisible();
      await expect(browser).toHaveURL('/time?date=2026-12-03');
      await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('1,5');
      expect(await services.database.query(minutes)).toEqual([{ minutes: '60' }]);
    });

    test('has the browser warn before closing only while there are changes', async ({
      browser,
      screen,
    }) => {
      const warns = () =>
        browser.evaluate(
          () => !window.dispatchEvent(new Event('beforeunload', { cancelable: true })),
        );

      expect(await warns()).toBe(true);
      await screen.getByRole('button', '変更を取り消す').tap();
      expect(await warns()).toBe(false);
    });

    test('goes on after taking them back', async ({ browser, screen, services }) => {
      await rowsOf(screen, closing).getByLabel('時間').fill('1,5');
      await firstDay(screen).tap();
      await screen.getByText(/ページは移っていません。/).waitFor();
      await screen.getByRole('button', '変更を取り消す').tap();
      await firstDay(screen).tap();

      await expect(browser).toHaveURL('/time?date=2026-12-01');
      expect(await services.database.query(minutes)).toEqual([{ minutes: '60' }]);
    });
  });
});

test.describe('time sheet without data', () => {
  test('leads to the projects while there are none', async ({ app, browser, screen, seed }) => {
    await seed({ members: [{ name: '佐藤' }] });
    await logIn(app, screen, '佐藤');
    await screen.getByRole('link', 'プロジェクトを登録する').tap();

    await expect(browser).toHaveURL('/projects');
  });
});

/** Opens a day of 佐藤 as 田中. */
async function openForOther(screen: Screen) {
  await screen.getByLabel('対象者').selectOption('佐藤');
  await screen.getByRole('heading', /佐藤の工数$/).waitFor();
}

test.describe('time sheet for others', () => {
  const denied = 'この人の工数を入力する権限がありません。';

  test.beforeEach(async ({ seed }) => {
    await seed({
      members: [{ name: '佐藤' }, { name: '鈴木' }, { name: '田中', canEnterForOthers: true }],
      projects: [{ product, name: closing }],
    });
  });

  test('is not offered without permission', async ({ app, browser, screen, services }) => {
    const [other] = await services.database.query("SELECT id FROM members WHERE name = '鈴木'");
    await logIn(app, screen, '佐藤');
    await app.open(`/time?date=2026-12-01&member=${String(other?.id)}`);

    // The URL no longer names the other member either.
    await expect(browser).toHaveURL('/time?date=2026-12-01');
    await expect(screen.getByLabel('対象者')).toHaveCount(0);
  });

  test('keeps the member after reloading', async ({ app, browser, screen }) => {
    await logIn(app, screen, '田中');
    await openForOther(screen);
    await browser.reload();

    await expect(screen.getByRole('heading', /佐藤の工数$/)).toBeVisible();
  });

  test('names who entered the time', async ({ app, screen, seed }) => {
    await seed({ entries: [entry] });
    await logIn(app, screen, '田中');
    await app.open('/time?date=2026-12-02');
    await openForOther(screen);
    await rowsOf(screen, closing).getByLabel('時間').fill('2');
    await save(screen).tap();
    await screen.getByText('保存しました。').waitFor();

    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-02');

    await expect(rowsOf(screen, closing)).toContainText('代理入力: 田中');
    await expect(rowsOf(screen, closing).getByLabel('時間')).toHaveValue('2:00');
  });

  test('saves for the member shown before switching to another', async ({
    app,
    screen,
    seed,
    services,
  }) => {
    await seed({ entries: [entry] });
    await logIn(app, screen, '田中');
    await app.open('/time?date=2026-12-02');
    await openForOther(screen);
    await rowsOf(screen, closing).getByLabel('時間').fill('2');
    await screen.getByLabel('対象者').selectOption('鈴木');
    await screen.getByRole('heading', /鈴木の工数$/).waitFor();

    expect(
      await services.database.query(
        `SELECT m.name, e.name AS entered_by FROM time_entries t
         JOIN members m ON m.id = t.member_id JOIN members e ON e.id = t.entered_by_id
         WHERE t.minutes = 120`,
      ),
    ).toEqual([{ name: '佐藤', entered_by: '田中' }]);
  });

  test('restores a deleted entry of the member', async ({ app, screen, seed, services }) => {
    await seed({ entries: [entry] });
    await logIn(app, screen, '田中');
    await app.open('/time?date=2026-12-01');
    await openForOther(screen);
    await rowsOf(screen, closing).getByRole('button', '削除').tap();
    await screen.getByRole('button', '元に戻す').tap();
    await screen.getByText('元に戻しました。').waitFor();

    await expect(rowsOf(screen, closing)).toContainText('代理入力: 田中');
    expect(
      await services.database.query(
        'SELECT m.name FROM time_entries t JOIN members m ON m.id = t.member_id',
      ),
    ).toEqual([{ name: '佐藤' }]);
  });

  test('stops naming them once the member changes the entry', async ({ app, screen, seed }) => {
    await seed({ entries: [{ ...entry, enteredBy: '田中' }] });
    await logIn(app, screen, '佐藤');
    await app.open('/time?date=2026-12-01');
    await screen.getByText('代理入力: 田中').waitFor();
    await rowsOf(screen, closing).getByLabel('時間').fill('2');
    await save(screen).tap();
    await screen.getByText('保存しました。').waitFor();

    await expect(screen.getByText('代理入力: 田中')).toHaveCount(0);
  });

  // The page still offers what the user could do when it was opened, so these reach the
  // checks on the server.
  test.describe('after losing permission', () => {
    test.beforeEach(async ({ app, screen, seed, services }) => {
      await seed({ entries: [entry] });
      await logIn(app, screen, '田中');
      await app.open('/time?date=2026-12-01');
      await openForOther(screen);
      await services.database.query('UPDATE members SET can_enter_for_others = false');
    });

    test('cannot record for others', async ({ screen, services }) => {
      await rowsOf(screen, closing).getByLabel('時間').fill('3');
      await save(screen).tap();

      await expect(screen.getByRole('alert')).toHaveText(denied);
      expect(await services.database.query('SELECT minutes FROM time_entries')).toEqual([
        { minutes: '60' },
      ]);
    });

    test('stays when moving on cannot save', async ({ browser, screen }) => {
      await rowsOf(screen, closing).getByLabel('時間').fill('3');
      await screen.getByLabel('対象者').selectOption('鈴木');

      await expect(screen.getByRole('alert')).toContainText(denied);
      await expect(browser).toHaveURL(/date=2026-12-01/);
      // The field names the member whose time is still shown.
      await expect(screen.getByRole('heading', /佐藤の工数$/)).toBeVisible();
      const shown = await browser.evaluate(
        () => document.querySelector<HTMLSelectElement>('#member')?.selectedOptions[0]?.text ?? '',
      );
      expect(shown).toBe('佐藤');
    });

    test('cannot restore the time of others', async ({ screen, services }) => {
      const { query } = services.database;
      await query('UPDATE members SET can_enter_for_others = true');
      await rowsOf(screen, closing).getByRole('button', '削除').tap();
      await screen.getByRole('button', '元に戻す').waitFor();
      await query('UPDATE members SET can_enter_for_others = false');
      await screen.getByRole('button', '元に戻す').tap();

      await expect(screen.getByRole('alert')).toHaveText(denied);
      await expect(screen.getByRole('button', '元に戻す')).toBeVisible();
      expect(await query('SELECT id FROM time_entries')).toHaveLength(0);
    });

    test('cannot delete the time of others', async ({ screen, services }) => {
      await rowsOf(screen, closing).getByRole('button', '削除').tap();

      await expect(screen.getByRole('alert')).toHaveText(denied);
      expect(await services.database.query('SELECT minutes FROM time_entries')).toHaveLength(1);
    });
  });
});
