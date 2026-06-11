import { test, expect } from '@playwright/test';

test.describe('Workspace page', () => {

  test('Workspace nav link is visible in HeroBar', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/');
    await expect(page.locator('.hero-bar')).toBeVisible();
    await expect(page.getByText('Workspace')).toBeVisible();

    expect(errors).toEqual([]);
  });

  test('clicking Workspace nav link navigates to /workspace', async ({ page }) => {
    await page.goto('/');
    await page.getByText('Workspace').click();
    await expect(page).toHaveURL(/\/workspace/);
  });

  test('Workspace page loads without JS errors', async ({ page }) => {
    const errors: string[] = [];
    page.on('pageerror', (err) => errors.push(err.message));

    await page.goto('/workspace');

    // HeroBar should still be visible
    await expect(page.locator('.hero-bar')).toBeVisible();

    // "Workspace" nav link should be active
    const workspaceLink = page.getByText('Workspace');
    await expect(workspaceLink).toBeVisible();

    expect(errors).toEqual([]);
  });

  test('Workspace shows "New terminal tab" button', async ({ page }) => {
    await page.goto('/workspace');
    await expect(page.getByLabel('New terminal tab')).toBeVisible();
  });

  test('Workspace opens with one tab by default', async ({ page }) => {
    await page.goto('/workspace');
    // First tab should be labelled "Shell 1"
    await expect(page.getByText('Shell 1', { exact: true })).toBeVisible();
  });

  test('clicking New terminal tab adds a second tab', async ({ page }) => {
    await page.goto('/workspace');

    // Initial state: one tab
    await expect(page.getByText('Shell 1', { exact: true })).toBeVisible();

    // Add a tab
    await page.getByLabel('New terminal tab').click();
    await expect(page.getByText('Shell 2', { exact: true })).toBeVisible();
  });

  test('closing a tab removes it', async ({ page }) => {
    await page.goto('/workspace');

    // Add a second tab so we can close one without emptying the list
    await page.getByLabel('New terminal tab').click();
    await expect(page.getByText('Shell 2', { exact: true })).toBeVisible();

    // Close the first tab
    await page.getByLabel('Close Shell 1').click();
    await expect(page.getByText('Shell 1', { exact: true })).not.toBeVisible();
    // Second tab remains
    await expect(page.getByText('Shell 2', { exact: true })).toBeVisible();
  });

  test('Workspace shows desktop-only placeholder in web mode', async ({ page }) => {
    // In web/Playwright mode there is no Tauri runtime, so the Terminal
    // component renders its placeholder instead of a real PTY canvas.
    await page.goto('/workspace');
    await expect(
      page.getByTestId('terminal-web-placeholder'),
    ).toBeVisible();
  });

  // ─── Phase 2: Supervisor sidebar ──────────────────────────────────────────────

  test('Supervisor sidebar is visible on the Workspace page', async ({ page }) => {
    await page.goto('/workspace');
    await expect(page.getByTestId('supervisor-sidebar')).toBeVisible();
  });

  test('Supervisor sidebar shows PROCESSES header', async ({ page }) => {
    await page.goto('/workspace');
    const sidebar = page.getByTestId('supervisor-sidebar');
    // Exact match on 'Processes' avoids matching 'No processes.' empty-state text
    await expect(sidebar.getByText('Processes', { exact: true })).toBeVisible();
  });

  test('Supervisor sidebar has Load YAML button', async ({ page }) => {
    await page.goto('/workspace');
    // Use role selector to distinguish the button from the empty-state hint text
    await expect(page.getByRole('button', { name: 'Load YAML' })).toBeVisible();
  });

  test('Supervisor sidebar has Refresh button', async ({ page }) => {
    await page.goto('/workspace');
    await expect(page.getByLabel('Refresh processes')).toBeVisible();
  });

  test('Supervisor sidebar shows empty state message when no processes defined', async ({ page }) => {
    await page.goto('/workspace');
    const sidebar = page.getByTestId('supervisor-sidebar');
    await expect(sidebar.getByText(/No processes/i)).toBeVisible();
  });

  // ─── Phase 3: ADO context panel ───────────────────────────────────────────────

  test('ADO context panel is present on the Workspace page', async ({ page }) => {
    await page.goto('/workspace');
    await expect(page.getByTestId('ado-panel')).toBeVisible();
  });

  test('ADO panel shows ADO CONTEXT toggle', async ({ page }) => {
    await page.goto('/workspace');
    await expect(page.getByTestId('ado-panel').getByText(/ADO Context/i)).toBeVisible();
  });

  test('ADO panel is collapsed by default and expands on click', async ({ page }) => {
    await page.goto('/workspace');
    const panel = page.getByTestId('ado-panel');

    // Default: Pull Requests tab not visible (panel collapsed)
    await expect(panel.getByText('Pull Requests')).not.toBeVisible();

    // Click handle to expand
    await panel.getByText(/ADO Context/i).click();
    await expect(panel.getByText('Pull Requests')).toBeVisible();
    await expect(panel.getByText('Branches')).toBeVisible();
    await expect(panel.getByText('Builds')).toBeVisible();
  });

  test('ADO panel shows "No pull requests found" in web mode', async ({ page }) => {
    await page.goto('/workspace');
    const panel = page.getByTestId('ado-panel');

    // Expand the panel
    await panel.getByText(/ADO Context/i).click();
    await expect(panel.getByText('Pull Requests')).toBeVisible();

    // In web/Playwright mode, no Tauri IPC — expect empty state
    await expect(panel.getByText(/No pull requests found/i)).toBeVisible();
  });

  test('ADO panel Branches tab shows empty state in web mode', async ({ page }) => {
    await page.goto('/workspace');
    const panel = page.getByTestId('ado-panel');
    await panel.getByText(/ADO Context/i).click();
    await panel.getByText('Branches').click();
    await expect(panel.getByText(/No branches found/i)).toBeVisible();
  });

  test('ADO panel Builds tab shows empty state in web mode', async ({ page }) => {
    await page.goto('/workspace');
    const panel = page.getByTestId('ado-panel');
    await panel.getByText(/ADO Context/i).click();
    await panel.getByText('Builds').click();
    await expect(panel.getByText(/No builds found/i)).toBeVisible();
  });

});
