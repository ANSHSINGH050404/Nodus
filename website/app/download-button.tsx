'use client'

import { useSyncExternalStore } from 'react'
import { ArrowDownRight } from 'lucide-react'
import { downloads } from './release'

const subscribe = () => () => {}
const unknownPlatform = () => null

function desktopPlatform() {
  const ua = navigator.userAgent
  if (/Android|iPhone|iPad|iPod|CrOS|Mobile/i.test(ua) ||
      (/Mac/i.test(ua) && navigator.maxTouchPoints > 1)) return null
  if (/Macintosh|Mac OS X/i.test(ua)) return 'macOS'
  if (/Windows NT/i.test(ua) && /Win64|x64|WOW64/i.test(ua) && !/ARM/i.test(ua)) return 'Windows'
  if (/Linux.*(?:x86_64|amd64)/i.test(ua)) return 'Linux'
  return null
}

export default function DownloadButton({ installer = false }: { installer?: boolean }) {
  const platform = useSyncExternalStore(subscribe, desktopPlatform, unknownPlatform)
  const file = downloads.find(item => item.platform === platform)
  const direct = file && (installer || platform === 'macOS')
  const href = direct ? file.url : installer ? '#platforms' : '/download'
  return (
    <div>
      <a className="button button-primary" href={href}>
        {file ? `${installer ? 'Download' : 'Get Nodus'} for ${platform}` : installer ? 'Choose a desktop download' : 'Get Nodus'}
        <ArrowDownRight size={16} aria-hidden="true" />
      </a>
      {installer && file && <p className="package-detail">{file.detail}</p>}
    </div>
  )
}
