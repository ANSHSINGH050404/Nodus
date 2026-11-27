import type { Metadata } from 'next'
import './globals.css'

export const metadata: Metadata = {
  title: 'Nodus — Your knowledge, interconnected',
  description:
    'A quiet, local-first space for Markdown notes. Follow ideas through links, backlinks, search, and a living graph.',
  applicationName: 'Nodus',
  icons: { icon: '/nodus-mark.svg' },
  openGraph: {
    title: 'Nodus — Your knowledge, interconnected',
    description: 'A quiet, local-first space for Markdown notes.',
    siteName: 'Nodus',
    type: 'website',
  },
}

export default function RootLayout({ children }: Readonly<{ children: React.ReactNode }>) {
  return (
    <html lang="en">
      <body>{children}</body>
    </html>
  )
}
