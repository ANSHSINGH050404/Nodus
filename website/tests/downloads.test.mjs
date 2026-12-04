import assert from 'node:assert/strict'
import test from 'node:test'
import { createHash } from 'node:crypto'
import { verifyDownload } from '../scripts/downloads.mjs'
import { siteOrigin } from '../app/site.ts'

const url = 'https://example.test/Nodus.exe'
const bytes = Buffer.from('installer fixture')
const digest = createHash('sha256').update(bytes).digest('hex')
const fetcher = (checksum, payload = bytes, status = 200) => async (path) => path.endsWith('.sha256')
  ? new Response(checksum)
  : new Response(payload, { status })

test('streams and verifies actual artifact contents', async () => {
  assert.deepEqual(await verifyDownload(url, { fetcher: fetcher(`${digest}  Nodus.exe\n`) }), { url, bytes: bytes.length })
})
test('rejects corrupted artifact, HTML checksum, wrong filename, missing artifact, and oversized response', async () => {
  await assert.rejects(verifyDownload(url, { fetcher: fetcher(`${digest}  Nodus.exe`, 'corrupt') }), /mismatch/)
  await assert.rejects(verifyDownload(url, { fetcher: fetcher('<html>Not found</html>') }), /Invalid checksum/)
  await assert.rejects(verifyDownload(url, { fetcher: fetcher(`${digest}  Other.exe`) }), /filename/)
  await assert.rejects(verifyDownload(url, { fetcher: fetcher(`${digest}  Nodus.exe`, 'missing', 404) }), /HTTP 404/)
  await assert.rejects(verifyDownload(url, { fetcher: fetcher(`${digest}  Nodus.exe`), maxBytes: 2 }), /budget/)
})
test('site origin accepts deployment origins and rejects paths or credentials', () => {
  assert.equal(siteOrigin('https://nodus.example/'), 'https://nodus.example')
  assert.throws(() => siteOrigin('https://example.com/path'), /origin/)
  assert.throws(() => siteOrigin('https://user:secret@example.com'), /origin/)
  assert.throws(() => siteOrigin('file:///tmp'), /origin/)
})
