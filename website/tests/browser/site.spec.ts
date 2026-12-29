import { expect, test } from '@playwright/test'
import AxeBuilder from '@axe-core/playwright'
import { INSTALLER_URL } from '../../app/release'

for (const path of ['/', '/download', '/guide', '/support', '/privacy', '/changelog']) {
  test(`${path} is reachable and has no serious accessibility violations`, async ({ page }, testInfo) => {
    const errors: string[] = []
    page.on('pageerror', (error) => errors.push(error.message))
    const response = await page.goto(path)
    expect(response?.status()).toBe(200)
    await expect(page.getByRole('heading', { level: 1 })).toBeVisible()
    expect(new URL((await page.locator('link[rel="canonical"]').getAttribute('href'))!).pathname).toBe(path)
    const { violations } = await new AxeBuilder({ page }).analyze()
    expect(violations.filter(({ impact }) => impact === 'serious' || impact === 'critical').map(({ id, nodes }) => ({ id, elements: nodes.map(({ target }) => target) }))).toEqual([])
    expect(errors).toEqual([])
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth + 1)).toBe(true)
    if (path === '/') {
      await page.screenshot({ path: testInfo.outputPath('home.png'), fullPage: true })
      await page.getByText('Explore the graph ↗', { exact: true }).click()
      const canvas = page.locator('.graph-canvas')
      await canvas.scrollIntoViewIfNeeded()
      await expect.poll(() => canvas.evaluate((element) => {
        const canvas = element as HTMLCanvasElement
        const pixels = canvas.getContext('2d')!.getImageData(0, 0, canvas.width, canvas.height).data
        let count = 0
        for (let index = 3; index < pixels.length; index += 4) if (pixels[index] > 100) count += 1
        return count
      })).toBeGreaterThan(500)
      await page.screenshot({ path: testInfo.outputPath('page.png') })
    }
    if (path === '/guide') await page.screenshot({ path: testInfo.outputPath('page.png'), fullPage: true })
  })
}

test('graph handles a frame timestamp earlier than animation startup', async ({ page }) => {
  const errors: string[] = []
  page.on('pageerror', (error) => errors.push(error.message))
  await page.addInitScript(() => {
    const requestFrame = window.requestAnimationFrame.bind(window)
    window.requestAnimationFrame = (callback) => requestFrame((time) => callback(time - 1000))
  })
  await page.goto('/')
  await page.getByText('Explore the graph', { exact: false }).click()
  const canvas = page.locator('.graph-canvas')
  await canvas.scrollIntoViewIfNeeded()
  await expect(canvas).toBeVisible()
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
  }))
  expect(errors).toEqual([])
})

test('instrument previews preserve search, links, and keyboard graph navigation', async ({ page }) => {
  await page.goto('/')
  await page.getByText('Try it ↗', { exact: true }).click()
  const search = page.getByRole('combobox')
  await search.fill('reading')
  await expect(page.getByRole('option')).toHaveCount(1)
  await search.press('Enter')
  await expect(page.locator('.switcher-opened')).toContainText('Reading notes')
  await page.getByRole('button', { name: 'Back to the switcher', exact: true }).click()
  await page.getByText('Follow a link ↗', { exact: true }).click()
  await expect(page.locator('.link-rendered')).toBeVisible()
  const { violations } = await new AxeBuilder({ page }).analyze()
  expect(violations.filter(({ impact }) => impact === 'serious' || impact === 'critical').map(({ id, nodes }) => ({ id, elements: nodes.map(({ target }) => target) }))).toEqual([])
  await page.getByText('Explore the graph ↗', { exact: true }).click()
  const graph = page.locator('.graph-canvas')
  await graph.focus()
  await graph.press('ArrowRight')
  await graph.press('Enter')
  await expect(page.locator('.graph-readout')).toHaveClass(/is-pinned/)
})

test('help links lead to useful pages and downloads stay external', async ({ page }) => {
  await page.goto('/')
  const support = page.getByRole('navigation', { name: 'Footer', exact: true }).getByRole('link', { name: 'Support', exact: true })
  await support.scrollIntoViewIfNeeded()
  await expect(support).toHaveAttribute('href', '/support')
  await support.click()
  await expect(page).toHaveURL(/\/support$/)
  await expect(page.getByRole('heading', { name: 'Get help with Nodus.' })).toBeVisible()
  await expect(page.getByRole('link', { name: 'Open a bug report on GitHub' })).toHaveAttribute('href', /github.com.*issues\/new/)
  await page.getByRole('link', { name: 'Downloads', exact: true }).click()
  await expect(page.getByRole('link', { name: 'Download installer for Windows' })).toHaveAttribute('href', INSTALLER_URL)
  await expect(page.getByRole('link', { name: 'Download unsigned Windows preview', exact: true })).toHaveCount(0)
})

test('crawler routes, social image, and response protections are served', async ({ request }) => {
  const robots = await request.get('/robots.txt')
  expect(robots.status()).toBe(200)
  expect(await robots.text()).toContain('/sitemap.xml')
  const sitemap = await request.get('/sitemap.xml')
  expect(sitemap.status()).toBe(200)
  expect(await sitemap.text()).toContain('/privacy</loc>')
  const image = await request.get('/opengraph-image')
  expect(image.status()).toBe(200)
  expect(image.headers()['content-type']).toContain('image/png')
  expect((await image.body()).length).toBeGreaterThan(1000)
  const home = await request.get('/')
  expect(home.headers()['x-content-type-options']).toBe('nosniff')
  expect(home.headers()['x-frame-options']).toBe('DENY')
})
