import { test as base } from '@e2e-dev/web';
import { expect, type App, type Screen } from 'e2e';
import type config from '../e2e.entra.config.ts';

/** Every test starts with an empty database. */
const test = base.extend<{ emptyDatabase: void }, {}, typeof config>({
  emptyDatabase: [
    async ({ services }, use) => {
      await services.database.reset();
      await use();
    },
    { auto: true },
  ],
});

const sato = { oid: '00000000-0000-0000-0000-000000000001', name: '佐藤' };
const tanaka = { oid: '00000000-0000-0000-0000-000000000002', name: '田中' };
const button = 'Microsoftでサインイン';

async function signIn(app: App, screen: Screen, path = '/time') {
  await app.open(path);
  await screen.getByRole('button', button).tap();
}

test.describe('sign-in with Entra ID', () => {
  test('returns to the page that was being opened', async ({ app, browser, screen, services }) => {
    await services.entra.answerWith({ user: sato });
    await signIn(app, screen, '/products?from=link');

    await expect(browser).toHaveURL('/products?from=link');
    await expect(screen.getByRole('banner').getByText('佐藤')).toBeVisible();
  });

  test('registers each user once, and lets only the first enter time for others', async ({
    app,
    screen,
    services,
  }) => {
    for (const user of [sato, tanaka, { ...sato, name: '佐藤(改姓)' }]) {
      await services.entra.answerWith({ user });
      await signIn(app, screen);
      await screen.getByRole('button', 'サインアウト').tap();
      await screen.getByRole('button', button).waitFor();
    }

    expect(
      await services.database.query(
        'SELECT name, can_enter_for_others, entra_oid FROM members ORDER BY id',
      ),
    ).toEqual([
      { name: '佐藤', can_enter_for_others: true, entra_oid: sato.oid },
      { name: '田中', can_enter_for_others: false, entra_oid: tanaka.oid },
    ]);
  });

  test('does not take over a member with the same name', async ({ app, screen, services }) => {
    await services.database.query(
      "INSERT INTO members (name, can_enter_for_others) VALUES ('佐藤', true)",
    );
    await services.entra.answerWith({ user: sato });
    await signIn(app, screen);

    await expect(screen.getByRole('alert')).toContainText('という名前のメンバーがすでにいます');
    expect(await services.database.query('SELECT token_hash FROM sessions')).toEqual([]);
  });

  test('explains that the sign-in was cancelled', async ({ app, screen, services }) => {
    await services.entra.answerWith({ error: 'access_denied' });
    await signIn(app, screen);

    await expect(screen.getByRole('alert')).toContainText('取り消された');
  });

  test('rejects an ID token from another sign-in', async ({ app, screen, services }) => {
    await services.entra.answerWith({ user: sato });
    await services.entra.replayNonce();
    await signIn(app, screen);

    await expect(screen.getByRole('alert')).toContainText('サインインできませんでした');
    expect(await services.database.query('SELECT id FROM members')).toEqual([]);
  });

  test('rejects a return that this browser did not start', async ({ app, screen }) => {
    await app.open('/auth/callback?code=stolen&state=forged');

    await expect(screen.getByRole('alert')).toContainText('有効期限が切れました');
  });

  test('ends the session on the server when signing out', async ({
    app,
    screen,
    services,
    browser,
  }) => {
    await services.entra.answerWith({ user: sato });
    await signIn(app, screen);
    await screen.getByRole('button', 'サインアウト').tap();
    await screen.getByRole('button', button).waitFor();
    await app.open('/time');

    await expect(browser).toHaveURL('/login?next=%2Ftime');
    expect(await services.database.query('SELECT token_hash FROM sessions')).toEqual([]);
  });

  test('asks again when the session has expired', async ({ app, browser, screen, services }) => {
    await services.entra.answerWith({ user: sato });
    await signIn(app, screen);
    await screen.getByRole('heading', '工数入力').waitFor();
    await services.database.query("UPDATE sessions SET expires_at = now() - interval '1 second'");
    await app.open('/projects');

    await expect(browser).toHaveURL('/login?next=%2Fprojects');
  });

  test('offers no way around it', async ({ app, browser, screen, services }) => {
    await services.database.query(
      "INSERT INTO members (name, can_enter_for_others) VALUES ('佐藤', true)",
    );
    await app.open('/login');
    await screen.getByRole('button', button).waitFor();
    const statuses = await browser.evaluate(async () => {
      document.cookie = 'current_member=1; path=/';
      const method = 'POST';
      const picked = await fetch('/login', { method, body: new URLSearchParams('member=1') });
      const registered = await fetch('/login/first', {
        method,
        body: new URLSearchParams('name=x'),
      });
      const time = await fetch('/time');
      return [picked.status, registered.status, new URL(time.url).pathname];
    });

    expect(statuses).toEqual([404, 404, '/login']);
  });
});
