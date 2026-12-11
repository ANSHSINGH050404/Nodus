import { expect, test } from '@playwright/test'

const visitors = [
  {
    platform: 'Windows',
    userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
    url: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-Setup-0.2.11.exe',
  },
  {
    platform: 'macOS',
    userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
    url: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-0.2.11-macOS-universal.dmg',
  },
  {
    platform: 'Linux',
    userAgent: 'Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36',
    url: 'https://github.com/ANSHSINGH050404/Nodus/releases/download/v0.2.11/Nodus-0.2.11-Linux-x86_64.tar.gz',
  },
  {
    platform: 'mobile',
    userAgent: 'Mozilla/5.0 (iPhone; CPU iPhone OS 17_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.0 Mobile/15E148 Safari/604.1',
    url: '#platforms',
  },
]

for (const visitor of visitors) {
  test.describe(`${visitor.platform} download journey`, () => {
    test.use({
      userAgent: visitor.userAgent,
      isMobile: visitor.platform === 'mobile',
      hasTouch: visitor.platform === 'mobile',
      viewport: visitor.platform === 'mobile' ? { width: 390, height: 844 } : { width: 1280, height: 800 },
    })

    test('home leads to the correct package and installation guidance', async ({ page }) => {
      await page.goto('/')
      const primaryDownloads = page.getByRole('link', { name: 'Download Nodus', exact: true })
      await expect(primaryDownloads).toHaveCount(2)
      for (const link of await primaryDownloads.all()) await expect(link).toHaveAttribute('href', '/download')
      await primaryDownloads.first().click()
      await expect(page).toHaveURL(/\/download$/)

      const primaryName = visitor.platform === 'mobile' ? 'Choose a desktop download' : `Download for ${visitor.platform}`
      await expect(page.getByRole('link', { name: primaryName, exact: true })).toHaveAttribute('href', visitor.url)
      await expect(page.getByRole('link', { name: 'Download installer for Windows', exact: true })).toBeVisible()
      await expect(page.getByRole('link', { name: 'Download DMG for macOS', exact: true })).toBeVisible()
      await expect(page.getByRole('link', { name: 'Download tar.gz for Linux', exact: true })).toBeVisible()

      if (visitor.platform === 'mobile') {
        await page.getByRole('link', { name: 'installation and recovery guide', exact: true }).click()
        await expect(page).toHaveURL(/\/guide$/)
      } else {
        await page.getByRole('link', { name: `${visitor.platform} installation steps`, exact: true }).click()
        await expect(page).toHaveURL(new RegExp(`/guide#install-${visitor.platform.toLowerCase()}$`))
        await expect(page.getByRole('heading', { name: visitor.platform, exact: true })).toBeVisible()
      }
      await expect(page.getByRole('heading', { name: 'Create and save your first note', exact: true })).toBeVisible()
      await expect(page.locator('main')).toContainText('Ctrl/Cmd+N')
      await expect(page.locator('main')).toContainText('Create Workspace')
      await expect(page.locator('main')).toContainText('Ctrl/Cmd+S')
    })
  })
}
