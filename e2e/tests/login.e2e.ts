import { expect } from 'e2e';
import { logIn, test } from './fixtures.ts';

const heading = '操作するユーザーを選ぶ';

test.describe('login', () => {
  test('returns to the page that was being opened', async ({ app, browser, screen, seed }) => {
    await seed({ members: [{ name: '佐藤' }, { name: '田中' }] });
    await app.open('/products?from=link');
    await screen.getByRole('heading', heading).waitFor();
    await screen.getByRole('button', '田中').tap();

    await expect(browser).toHaveURL('/products?from=link');
    await expect(screen.getByText('田中')).toBeVisible();
  });

  test('opens the time page from the start page', async ({ app, browser, screen, seed }) => {
    await seed({ members: [{ name: '佐藤' }] });
    await app.open('/');
    await screen.getByRole('button', '佐藤').tap();

    await expect(browser).toHaveURL('/time');
    await expect(browser).toHaveTitle('工数入力 | 工数管理');
  });

  test('does not leave the application', async ({ app, browser, screen, seed }) => {
    await seed({ members: [{ name: '佐藤' }] });
    await app.open(`/login?next=${encodeURIComponent('//example.com/')}`);
    await screen.getByRole('button', '佐藤').tap();

    await expect(browser).toHaveURL('/time');
  });

  test('switches to someone else', async ({ app, browser, screen, seed }) => {
    await seed({ members: [{ name: '佐藤' }, { name: '田中' }] });
    await logIn(app, screen, '佐藤');
    await screen.getByRole('link', '切り替える').tap();
    await screen.getByRole('button', '田中').tap();

    await expect(browser).toHaveURL('/time');
    await expect(screen.getByRole('banner').getByText('田中')).toBeVisible();
  });

  test('registers the first member, who can enter time for others', async ({
    app,
    browser,
    screen,
    services,
  }) => {
    await app.open('/members');
    await screen.getByLabel('名前').fill('佐藤');
    await screen.getByRole('button', '登録して始める').tap();

    await expect(browser).toHaveURL('/members');
    expect(await services.database.query('SELECT name, can_enter_for_others FROM members')).toEqual(
      [{ name: '佐藤', can_enter_for_others: true }],
    );
  });

  test('explains why the first member cannot be registered', async ({ app, screen }) => {
    await app.open('/login');
    await screen.getByLabel('名前').fill('  ');
    await screen.getByRole('button', '登録して始める').tap();

    await expect(screen.getByRole('alert')).toHaveText('名前を入力してください。');
  });

  test('asks again after the current user was deleted', async ({ app, screen, seed, services }) => {
    await seed({ members: [{ name: '佐藤' }, { name: '田中' }] });
    await logIn(app, screen, '佐藤');
    await services.database.query("DELETE FROM members WHERE name = '佐藤'");
    await app.open('/projects');

    await expect(screen.getByRole('heading', heading)).toBeVisible();
    await expect(screen.getByRole('button', '佐藤')).toHaveCount(0);
  });

  test('guards every page', async ({ app, browser, screen, seed }) => {
    await seed({ members: [{ name: '佐藤' }] });
    await app.open('/login');
    await screen.getByRole('heading', heading).waitFor();

    const pages = await browser.evaluate(async () => {
      const paths = ['/', '/time', '/projects', '/products', '/members'];
      return Promise.all(paths.map(async (path) => new URL((await fetch(path)).url).pathname));
    });

    expect(pages).toEqual(pages.map(() => '/login'));
  });

  // The runtime sends these to addresses that change with the source, so the page that is
  // still open after the user was deleted provides them.
  test('guards the procedures', async ({ app, browser, screen, seed, services }) => {
    await seed({ members: [{ name: '佐藤' }] });
    await logIn(app, screen, '佐藤');
    await app.open('/products');
    await screen.getByRole('heading', 'プロダクト').waitFor();
    await screen.getByRole('button', '登録する').tap();
    await screen.getByLabel('プロダクト名').waitFor();
    await browser.clearCookies();
    await screen.getByLabel('プロダクト名').fill('会計システム');
    const [response] = await Promise.all([
      browser.waitForResponse({ method: 'POST', url: /./ }),
      screen.getByRole('button', '登録').tap(),
    ]);

    expect(response.status).toBe(401);
    expect(await services.database.query('SELECT name FROM products')).toEqual([]);
  });
});
