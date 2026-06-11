import { test, expect } from '@playwright/test';

test.describe('reflog smoke tests', () => {

  test('Overview page loads without errors', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/');
    await expect(page.getByText('reflog', { exact: true })).toBeVisible();
    await expect(page.locator('.hero-bar')).toBeVisible();

    // Should have repo filter pills
    await expect(page.locator('.filter-pill').first()).toBeVisible();

    // Should have category tab bar
    await expect(page.locator('.tab-bar')).toBeVisible();

    // No JS errors
    expect(errors).toEqual([]);
  });

  test('PR table renders with data', async ({ page }) => {
    await page.goto('/');
    // Wait for data to load
    await page.waitForSelector('.data-table', { timeout: 10000 });
    // Should have at least one PR row
    const rows = page.locator('.data-table tbody tr');
    expect(await rows.count()).toBeGreaterThan(0);
  });

  test('clicking a PR row does not crash', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));
    await page.goto('/');
    await page.waitForSelector('.data-table tbody tr', { timeout: 10000 });
    await page.locator('.data-table tbody tr').first().click();
    // Brief wait to catch any post-click errors
    await page.waitForTimeout(1000);
    expect(errors).toHaveLength(0);
  });

  test('Activity Log tab shows timeline', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/');
    // Click Activity Log tab
    await page.locator('.tab-item', { hasText: 'Activity Log' }).click();
    await page.waitForSelector('.timeline-track', { timeout: 10000 });
    await expect(page.locator('.timeline-node').first()).toBeVisible();
    // Should have My Activity / Team Activity filter
    await expect(page.getByText('My Activity')).toBeVisible();
    await expect(page.getByText('Team Activity')).toBeVisible();

    expect(errors).toEqual([]);
  });

  test('Settings page loads', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/settings');
    await expect(page.getByRole('heading', { name: 'Settings' })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Save all settings' })).toBeVisible();

    // Should have config fieldsets
    await expect(page.locator('legend', { hasText: 'Identity' })).toBeVisible();
    await expect(page.locator('legend', { hasText: 'Azure DevOps' })).toBeVisible();

    expect(errors).toEqual([]);
  });

  test('repo filter pills toggle correctly', async ({ page }) => {
    await page.goto('/');
    await page.waitForSelector('.filter-pill', { timeout: 10000 });

    // Click a repo pill
    const pills = page.locator('.filter-pill');
    const secondPill = pills.nth(1);
    await secondPill.click();
    await expect(secondPill).toHaveClass(/active/);

    // Click again to deselect
    await secondPill.click();
    // First pill (All) should be active
    await expect(pills.first()).toHaveClass(/active/);
  });

  test('category tabs switch content', async ({ page }) => {
    await page.goto('/');
    await page.waitForSelector('.tab-bar', { timeout: 10000 });

    // Click Branches tab
    await page.locator('.tab-item', { hasText: 'Branches' }).click();
    await expect(page.locator('.tab-item', { hasText: 'Branches' })).toHaveClass(/active/);
  });

  test('no console errors on any page', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/');
    await page.waitForTimeout(2000);

    await page.goto('/settings');
    await page.waitForTimeout(2000);

    expect(errors).toEqual([]);
  });
});
