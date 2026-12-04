import { createHash } from 'node:crypto'

export async function verifyDownload(url, { fetcher = fetch, maxBytes = 1024 * 1024 * 1024 } = {}) {
  const filename = decodeURIComponent(new URL(url).pathname.split('/').pop())
  const options = { signal: AbortSignal.timeout(180_000), redirect: 'follow' }
  const checksum = await fetcher(`${url}.sha256`, options)
  if (!checksum.ok) throw new Error(`Checksum HTTP ${checksum.status}: ${url}`)
  const text = await checksum.text()
  const match = /^([a-f\d]{64})[ \t]+\*?([^\r\n]+)[\r\n]*$/i.exec(text)
  if (!match || match[2] !== filename) throw new Error(`Invalid checksum or filename: ${url}`)
  const artifact = await fetcher(url, options)
  if (!artifact.ok || !artifact.body) throw new Error(`Artifact HTTP ${artifact.status}: ${url}`)
  const hash = createHash('sha256')
  let bytes = 0
  const reader = artifact.body.getReader()
  try {
    while (true) {
      const { done, value } = await reader.read()
      if (done) break
      bytes += value.byteLength
      if (bytes > maxBytes) throw new Error(`Artifact exceeds download budget: ${url}`)
      hash.update(value)
    }
    if (!bytes || hash.digest('hex') !== match[1].toLowerCase()) throw new Error(`SHA-256 mismatch or empty artifact: ${url}`)
  } finally {
    await reader.cancel().catch(() => {})
    reader.releaseLock()
  }
  return { url, bytes }
}
