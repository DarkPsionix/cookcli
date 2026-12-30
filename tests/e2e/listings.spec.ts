import { test, expect } from '@playwright/test';

test.describe('Front page', () => {
  test('features a recipe and leads to the categories and cuisines', async ({ page }) => {
    await page.goto('/');
    const title = await page.locator('.hero h1').innerText();
    await page.getByRole('link', { name: 'View recipe' }).click();
    await expect(page.locator('h1')).toHaveText(title);

    await page.goto('/');
    await page.locator('.pills a', { hasText: 'Breakfast' }).click();
    await expect(page).toHaveURL(/\/directory\/Breakfast$/);
    await expect(page.locator('.browse-nav a[aria-current="page"]')).toContainText('Breakfast');
  });

  test('has no horizontal overflow on a phone', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    for (const path of ['/', '/recipes', '/categories', '/cuisines', '/recipe/Risotto']) {
      await page.goto(path);
      const extra = await page.evaluate(
        () => document.documentElement.scrollWidth - document.documentElement.clientWidth,
      );
      expect(extra, path).toBe(0);
    }
  });

  test('the menu leads everywhere on a phone', async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto('/');
    await page.locator('#more-toggle').click();
    await expect(page.locator('#more-toggle')).toHaveAttribute('aria-expanded', 'true');
    await page.locator('#more-dropdown').getByRole('link', { name: 'Categories' }).click();
    await expect(page).toHaveURL(/\/categories$/);
  });
});

test.describe('Catalogue filter', () => {
  const shown = '#recipes-grid .recipe-card:visible';

  test('by category, kept in the URL', async ({ page }) => {
    await page.goto('/recipes');
    const all = await page.locator(shown).count();
    await page.locator('.chip', { hasText: 'Breakfast' }).click();
    const some = await page.locator(shown).count();
    expect(some).toBeGreaterThan(0);
    expect(some).toBeLessThan(all);
    await expect(page.locator('#catalogue-count')).toHaveText(new RegExp(`^${some} recipes?$`));

    await page.reload();
    await expect(page.locator('.chip[aria-pressed="true"]')).toHaveText('Breakfast');
    await expect(page.locator(shown)).toHaveCount(some);
  });

  test('by name, and by an ingredient only the server knows', async ({ page }) => {
    await page.goto('/recipes');
    const field = page.locator('#catalogue-search');
    await field.fill('pancak');
    await expect(page.locator(shown).filter({ hasText: 'Easy Pancakes' })).toBeVisible();
    await field.fill('lemongrass zzz');
    await expect(page.locator('#catalogue-none')).toBeVisible();
    await field.fill('arborio');
    await expect(page.locator(shown).first()).toBeVisible();
  });
});

test.describe('Recipe steps', () => {
  test('are ticked by their number or text, for as long as the tab', async ({ page }) => {
    await page.goto('/recipe/Risotto');
    const numbers = page.locator('.step-number');
    const total = await numbers.count();
    const progress = page.locator('#steps-progress');
    await expect(progress).toHaveText(new RegExp(`^0 / ${total} `));

    await numbers.first().click();
    await expect(numbers.first()).toHaveAttribute('aria-pressed', 'true');
    await expect(progress).toHaveText(new RegExp(`^1 / ${total} `));

    await page.reload();
    await expect(numbers.first()).toHaveAttribute('aria-pressed', 'true');
    await page.locator('.step-body').first().click({ position: { x: 2, y: 2 } });
    await expect(progress).toHaveText(new RegExp(`^0 / ${total} `));
  });
});
