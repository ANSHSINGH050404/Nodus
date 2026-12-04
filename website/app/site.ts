export function siteOrigin(value = process.env.SITE_URL ?? process.env.NEXT_PUBLIC_SITE_URL ?? 'https://nodus-pi-sand.vercel.app') {
  const url = new URL(value)
  if (!['https:', 'http:'].includes(url.protocol) || url.username || url.password || url.pathname !== '/' || url.search || url.hash) {
    throw new Error('SITE_URL must be an HTTP(S) origin without credentials, paths, or query parameters')
  }
  return url.origin
}

export const SITE_ORIGIN = siteOrigin()
