import { expect } from 'e2e';
import { test } from './fixtures.ts';

// Temporary: shows what the pull request gets when a test fails. Removed before review.
test('わざと失敗する', async ({ app, screen }) => {
  await app.open('/members');
  await expect(screen.getByRole('cell', '存在しない')).toBeVisible();
});
