import type { MetadataRoute } from 'next'
import { SITE_ORIGIN } from './site'

export default function sitemap(): MetadataRoute.Sitemap {
  return ['/', '/download', '/changelog', '/guide', '/privacy', '/support'].map((path) => ({ url: new URL(path, SITE_ORIGIN).href }))
}
