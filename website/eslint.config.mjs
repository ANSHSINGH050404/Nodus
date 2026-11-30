import { defineConfig, globalIgnores } from 'eslint/config'
import nextVitals from 'eslint-config-next/core-web-vitals'
import nextTs from 'eslint-config-next/typescript'

export default defineConfig([
  ...nextVitals,
  ...nextTs,
  // stageshow/ is a vendored MIT-licensed demo kit, kept as shipped upstream.
  globalIgnores(['.next/**', 'out/**', 'build/**', 'next-env.d.ts', 'stageshow/**']),
])
