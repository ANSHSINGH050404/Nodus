import type { Metadata, Viewport } from 'next'
import { Geist_Mono, Instrument_Serif } from 'next/font/google'
import localFont from 'next/font/local'
import { SoundProvider } from './sound'
import './globals.css'
import './guide.css'
import './redesign.css'
import { SITE_ORIGIN } from './site'

const geist = localFont({
  src: '../public/fonts/InterVariable.ttf',
  variable: '--font-geist',
  display: 'swap',
})

const geistMono = Geist_Mono({
  subsets: ['latin'],
  variable: '--font-geist-mono',
  display: 'swap',
})

const instrument = Instrument_Serif({
  subsets: ['latin'],
  weight: '400',
  style: ['normal', 'italic'],
  variable: '--font-instrument',
  display: 'swap',
})

export const metadata: Metadata = {
  metadataBase: new URL(SITE_ORIGIN),
  title: 'Nodus — Notes that remember each other',
  description:
    'A local-first notebook for thoughts that refuse to stay in one place. Plain Markdown, WikiLinks, backlinks, a quick switcher, and a living graph.',
  applicationName: 'Nodus',
  icons: {
    icon: [{ url: '/favicon.png', type: 'image/png', sizes: '64x64' }],
    apple: [{ url: '/apple-touch-icon.png', sizes: '180x180' }],
  },
  openGraph: {
    title: 'Nodus — Notes that remember each other',
    description:
      'A local-first notebook for thoughts that connect. Plain Markdown, WikiLinks, backlinks, and a living graph.',
    siteName: 'Nodus',
    type: 'website',
  },
  twitter: {
    card: 'summary_large_image',
    images: ['/opengraph-image'],
    title: 'Nodus — Notes that remember each other',
    description:
      'A local-first notebook for thoughts that connect. Plain Markdown, WikiLinks, backlinks, and a living graph.',
  },
}

export const viewport: Viewport = {
  themeColor: '#f7f7f0',
  colorScheme: 'light',
}

export default function RootLayout({
  children,
}: Readonly<{ children: React.ReactNode }>) {
  return (
    <html
      lang="en"
      className={`${geist.variable} ${geistMono.variable} ${instrument.variable}`}
    >
      <body>
        <SoundProvider>{children}</SoundProvider>
      </body>
    </html>
  )
}
