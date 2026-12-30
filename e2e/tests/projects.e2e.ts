import { expect, type Screen } from 'e2e';
import { logIn, test } from './fixtures.ts';

const row = (screen: Screen, name: string) => screen.getByRole('row').filter({ hasText: name });

test.describe('projects', () => {
  const actions = '修正 削除';

  test('adds up the time of each project', async ({ app, screen, seed }) => {
    const accounting = { product: '会計システム', project: '保守' };
    const payroll = { product: '給与システム', project: '保守' };
    await seed({
      members: [{ name: '佐藤' }, { name: '田中', canEnterForOthers: true }],
      projects: [
        // The same name under two products, which must stay apart.
        { product: '会計システム', name: '保守', capitalized: false },
        { product: '給与システム', name: '保守', capitalized: true },
        { product: '給与システム', name: '移行' },
      ],
      entries: [
        // More than a day in total, from two members, two dates, and an entry for someone else.
        { ...accounting, member: '佐藤', date: '2026-12-01', minutes: 1440 },
        { ...accounting, member: '佐藤', date: '2026-12-02', minutes: 95 },
        { ...accounting, member: '田中', date: '2026-12-02', minutes: 30 },
        { ...accounting, member: '佐藤', enteredBy: '田中', date: '2026-12-02', minutes: 30 },
        { ...payroll, member: '佐藤', date: '2026-12-01', minutes: 7 },
      ],
    });

    await logIn(app, screen, '佐藤');
    await app.open('/projects');

    // By product and project name, in code point order.
    await expect(screen.getByRole('cell')).toHaveText([
      ...['1', '会計システム', '保守', '対象外', '26:35', actions],
      ...['2', '給与システム', '保守', '対象', '0:07', actions],
      ...['3', '給与システム', '移行', '未判定', '0:00', actions],
    ]);
  });

  test('keeps a project that has time', async ({ app, browser, screen, seed }) => {
    const product = '会計システム';
    await seed({
      members: [{ name: '佐藤' }],
      projects: [
        { product, name: '保守' },
        { product, name: '移行' },
      ],
      entries: [{ product, project: '移行', member: '佐藤', date: '2026-12-01', minutes: 60 }],
    });
    await logIn(app, screen, '佐藤');
    await app.open('/projects');
    await row(screen, '移行').getByRole('button', '削除').tap();
    const dialog = screen.getByRole('dialog');
    await dialog.getByRole('button', '削除する').tap();
    await dialog.getByText('工数が記録されているプロジェクトは削除できません。').waitFor();

    await browser.reload();

    await expect(screen.getByRole('cell')).toHaveText([
      ...['1', product, '保守', '未判定', '0:00', actions],
      ...['2', product, '移行', '未判定', '1:00', actions],
    ]);
  });

  test('takes a new member and project through to the total', async ({ app, screen }) => {
    const cell = (text: string) => screen.getByRole('cell', text);
    await app.open('/members');
    await screen.getByLabel('名前').fill('佐藤');
    await screen.getByRole('button', '登録して始める').tap();
    await cell('佐藤').waitFor();
    await app.open('/projects');
    // Without a product, the page leads to them.
    await screen.getByRole('link', 'プロダクトを登録する').tap();
    await screen.getByRole('button', '登録する').tap();
    await screen.getByLabel('プロダクト名').fill('会計システム');
    await screen.getByRole('button', '登録').tap();
    await cell('会計システム').waitFor();
    await app.open('/projects');
    await screen.getByRole('button', '登録する').tap();
    await screen.getByLabel('プロダクト').selectOption('会計システム');
    await screen.getByLabel('プロジェクト名').fill('月次締め');
    await screen.getByLabel('資産計上').selectOption('対象');
    await screen.getByRole('button', '登録').tap();
    await cell('月次締め').waitFor();

    await app.open('/time');
    // Nothing was recorded before, so the first row asks for the project.
    await screen.getByLabel('プロジェクトを番号か名前で検索').fill('月次');
    await screen.getByRole('option', /会計システム \/ 月次締め$/).tap();
    await screen.getByLabel('時間').fill('1:30');
    await screen.getByRole('button', '保存').tap();
    await screen.getByText('保存しました。').waitFor();
    await app.open('/projects');

    await expect(screen.getByRole('cell')).toHaveText([
      ...['1', '会計システム', '月次締め', '対象', '1:30', actions],
    ]);
  });

  test.describe('changing the category', () => {
    const product = '会計システム';
    const notice = /^このプロジェクトには 1:00 の工数があります。/;

    test.beforeEach(async ({ app, screen, seed }) => {
      await seed({
        members: [{ name: '佐藤' }],
        projects: [
          { product, name: '保守' },
          { product, name: '移行', capitalized: true },
        ],
        entries: [{ product, project: '移行', member: '佐藤', date: '2026-12-01', minutes: 60 }],
      });
      await logIn(app, screen, '佐藤');
      await app.open('/projects');
    });

    test('warns about recorded time before saving', async ({ screen, services }) => {
      await row(screen, '移行').getByRole('button', '修正').tap();
      await screen.getByLabel('資産計上').selectOption('対象外');
      await screen.getByText(notice).waitFor();
      await screen.getByRole('button', '保存').tap();
      await row(screen, '対象外').waitFor();

      expect(
        await services.database.query('SELECT name, capitalized FROM projects ORDER BY id'),
      ).toEqual([
        { name: '保守', capitalized: null },
        { name: '移行', capitalized: false },
      ]);
    });

    test('does not warn while the category is the same', async ({ screen }) => {
      await row(screen, '移行').getByRole('button', '修正').tap();
      await screen.getByLabel('プロジェクト名').fill('移行作業');

      await expect(screen.getByLabel('資産計上')).toHaveValue('yes');
      await expect(screen.getByText(notice)).toBeHidden();
    });

    test('does not warn without recorded time', async ({ screen }) => {
      await row(screen, '保守').getByRole('button', '修正').tap();
      await screen.getByLabel('資産計上').selectOption('対象');

      await expect(screen.getByLabel('資産計上')).toHaveValue('yes');
      await expect(screen.getByText(/の工数があります。/)).toHaveCount(0);
    });
  });
});
