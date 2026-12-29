import { expect, type Screen } from 'e2e';
import { test } from './fixtures.ts';

test.describe('todos', () => {
  const first = '見積書を送る';
  const second = '議事録を書く';

  const item = (screen: Screen, title: string) =>
    screen.getByRole('listitem').filter({ has: screen.getByText(title) });

  async function addTodo(screen: Screen, title: string) {
    await screen.getByPlaceholder('What needs doing?').fill(title);
    await screen.getByRole('button', 'Add').tap();
    await item(screen, title).waitFor();
  }

  test.beforeEach(async ({ app, screen }) => {
    await app.open('/todos');
    await screen.getByText('Nothing to do.').waitFor();
  });

  test('is reachable from the home page', async ({ app, browser, screen }) => {
    await app.open('/');
    await screen.getByRole('link', 'Todo example').tap();

    await expect(browser).toHaveURL('/todos');
    await expect(screen.getByRole('heading', 'Todos')).toBeVisible();
  });

  test('adds a todo to the end of the list and clears the input', async ({ screen }) => {
    await addTodo(screen, first);
    await addTodo(screen, second);

    await expect(screen.getByRole('listitem')).toContainText([first, second]);
    await expect(screen.getByRole('listitem')).toHaveCount(2);
    await expect(screen.getByPlaceholder('What needs doing?')).toHaveValue('');
  });

  test('keeps a todo after a reload', async ({ browser, screen }) => {
    await addTodo(screen, first);

    await browser.reload();

    await expect(item(screen, first)).toBeVisible();
  });

  test('does not add a todo with a blank title', async ({ browser, screen }) => {
    const title = screen.getByPlaceholder('What needs doing?');
    await title.fill('   ');
    await screen.getByRole('button', 'Add').tap();
    // The page clears the input once the server has answered.
    await expect(title).toHaveValue('');

    await browser.reload();

    await expect(screen.getByText('Nothing to do.')).toBeVisible();
  });

  // These act on the second todo and check that the first is unchanged, so changing the
  // wrong row fails.

  test('marks a todo as done', async ({ browser, screen }) => {
    await addTodo(screen, first);
    await addTodo(screen, second);

    await item(screen, second).getByRole('button', 'Done').tap();
    await item(screen, second).getByRole('button', 'Undo').waitFor();
    await browser.reload();

    await expect(item(screen, second).getByRole('button', 'Undo')).toBeVisible();
    await expect(item(screen, first).getByRole('button', 'Done')).toBeVisible();
  });

  test('marks a done todo as not done', async ({ browser, screen }) => {
    await addTodo(screen, first);
    await addTodo(screen, second);
    for (const title of [first, second]) {
      await item(screen, title).getByRole('button', 'Done').tap();
      await item(screen, title).getByRole('button', 'Undo').waitFor();
    }

    await item(screen, second).getByRole('button', 'Undo').tap();
    await item(screen, second).getByRole('button', 'Done').waitFor();
    await browser.reload();

    await expect(item(screen, second).getByRole('button', 'Done')).toBeVisible();
    await expect(item(screen, first).getByRole('button', 'Undo')).toBeVisible();
  });

  test('deletes a todo', async ({ browser, screen }) => {
    await addTodo(screen, first);
    await addTodo(screen, second);

    await item(screen, second).getByRole('button', 'Delete').tap();
    await item(screen, second).waitFor({ state: 'hidden' });
    await browser.reload();

    await expect(item(screen, first)).toBeVisible();
    await expect(screen.getByRole('listitem')).toHaveCount(1);
  });
});
