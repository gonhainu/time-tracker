import { expect, type Screen } from 'e2e';
import { logIn, test } from './fixtures.ts';

const row = (screen: Screen, name: string) => screen.getByRole('row').filter({ hasText: name });

const actions = '修正 削除';

// These act on the second item shown and check that the first is unchanged.
test.describe('registration', () => {
  test.beforeEach(async ({ app, screen, seed }) => {
    await seed({
      members: [{ name: '佐藤' }, { name: '田中', canEnterForOthers: true }],
      projects: [{ product: '会計システム', name: '保守' }],
    });
    await logIn(app, screen, '佐藤');
  });

  test('opens the form only when asked, with the focus in it', async ({ app, screen }) => {
    await app.open('/members');
    await expect(screen.getByLabel('名前')).toHaveCount(0);
    await screen.getByRole('button', '登録する').tap();

    await expect(screen.getByLabel('名前')).toBeFocused();
  });

  test('registers a member', async ({ app, screen }) => {
    await app.open('/members');
    await screen.getByRole('button', '登録する').tap();
    await screen.getByLabel('名前').fill('鈴木');
    await screen.getByRole('button', '登録').tap();
    await row(screen, '鈴木').waitFor();

    await expect(screen.getByLabel('名前')).toHaveCount(0);
    await expect(screen.getByRole('button', '登録する')).toBeFocused();
  });

  test('changes a member in the place of its row', async ({ app, screen }) => {
    await app.open('/members');
    await row(screen, '田中').getByRole('button', '修正').tap();
    const form = screen.getByRole('table').getByLabel('名前');
    await form.fill('高橋');
    await screen.getByRole('button', '保存').tap();
    await row(screen, '高橋').waitFor();

    await expect(screen.getByRole('cell')).toHaveText([
      ...['佐藤', 'できない', actions],
      ...['高橋', 'できる', actions],
    ]);
  });

  test('shows the values of the row when another form was open', async ({ app, screen }) => {
    await app.open('/members');
    await row(screen, '佐藤').getByRole('button', '修正').tap();
    await screen.getByLabel('名前').fill('書きかけ');
    await row(screen, '田中').getByRole('button', '修正').tap();
    await row(screen, '佐藤').waitFor();

    await expect(screen.getByLabel('名前')).toHaveValue('田中');
    await expect(screen.getByLabel('他の人の工数を代理で入力できる')).toBeChecked();
  });

  test('shows the current user’s new name and permission in the header', async ({
    app,
    screen,
  }) => {
    await app.open('/members');
    await row(screen, '佐藤').getByRole('button', '修正').tap();
    await screen.getByLabel('名前').fill('斎藤');
    await screen.getByLabel('他の人の工数を代理で入力できる').check();
    await screen.getByRole('button', '保存').tap();

    await expect(screen.getByRole('banner').getByText('斎藤')).toBeVisible();
    await expect(screen.getByRole('link', '集計と出力')).toBeVisible();
  });

  test('explains a name that is taken and keeps it', async ({ app, screen }) => {
    await app.open('/members');
    await screen.getByRole('button', '登録する').tap();
    await screen.getByLabel('名前').fill('田中');
    await screen.getByRole('button', '登録').tap();

    await expect(screen.getByText('同じ名前のメンバーがいます。')).toBeVisible();
    await expect(screen.getByLabel('名前')).toHaveValue('田中');
  });

  test('keeps the input when the server fails', async ({ app, browser, screen }) => {
    await app.open('/products');
    await screen.getByRole('button', '登録する').tap();
    await screen.getByLabel('プロダクト名').fill('給与システム');
    await browser.route('**/*', (route) =>
      route.request.method === 'POST' ? route.fulfill({ status: 500 }) : route.continue(),
    );
    await screen.getByRole('button', '登録').tap();

    await expect(screen.getByText(/^保存できませんでした。/)).toBeVisible();
    await expect(screen.getByLabel('プロダクト名')).toHaveValue('給与システム');
  });

  test('says that the form could not be opened', async ({ app, browser, screen }) => {
    await app.open('/products');
    await screen.getByRole('button', '登録する').waitFor();
    await browser.route('**/runtime/shards/**', (route) => route.fulfill({ status: 500 }));
    await screen.getByRole('button', '登録する').tap();

    await expect(screen.getByText(/^一覧を更新できませんでした。/)).toBeVisible();
  });

  test('deletes a member after asking', async ({ app, screen }) => {
    await app.open('/members');
    await row(screen, '田中').getByRole('button', '削除').tap();
    await screen.getByRole('dialog').getByRole('button', '削除する').tap();
    await row(screen, '田中').waitFor({ state: 'hidden' });

    await expect(screen.getByRole('dialog')).not.toBeVisible();
    await expect(screen.getByRole('cell')).toHaveText(['佐藤', 'できない', actions]);
  });

  test('keeps a member when the question is declined', async ({ app, screen, services }) => {
    await app.open('/members');
    await row(screen, '田中').getByRole('button', '削除').tap();
    await screen.getByRole('dialog').getByRole('button', 'やめる').tap();

    await expect(screen.getByRole('dialog')).not.toBeVisible();
    expect(await services.database.query('SELECT name FROM members')).toHaveLength(2);
  });

  test('explains why a product cannot be deleted', async ({ app, screen }) => {
    await app.open('/products');
    await row(screen, '会計システム').getByRole('button', '削除').tap();
    await screen.getByRole('dialog').getByRole('button', '削除する').tap();

    await expect(screen.getByText('プロジェクトがあるプロダクトは削除できません。')).toBeVisible();
    await expect(row(screen, '会計システム')).toHaveCount(1);
  });

  test('asks who is there after the current user is deleted', async ({ app, browser, screen }) => {
    await app.open('/members');
    await row(screen, '佐藤').getByRole('button', '削除').tap();
    await screen.getByRole('dialog').getByRole('button', '削除する').tap();

    await expect(screen.getByRole('heading', '操作するユーザーを選ぶ')).toBeVisible();
    await expect(browser).toHaveURL(/\/login\?/);
  });
});
