import { downloads, WINDOWS_PREVIEW } from '../app/release.ts'
import { verifyDownload } from './downloads.mjs'

const urls = [...new Set([...downloads.flatMap(({ url, alternate }) => alternate ? [url, alternate] : [url]), WINDOWS_PREVIEW.installerUrl])]
let failures = 0
for (const url of urls) {
  try {
    const { bytes } = await verifyDownload(url)
    console.log(`PASS ${bytes} bytes verified: ${url}`)
  } catch (error) {
    failures += 1
    console.error(`FAIL ${error.message}`)
  }
}
if (failures) process.exitCode = 1
