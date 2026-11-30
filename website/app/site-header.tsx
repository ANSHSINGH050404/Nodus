'use client'

import Image from 'next/image'
import { useEffect, useState } from 'react'
import { ArrowDownRight, Github, Volume2, VolumeX } from 'lucide-react'
import { useSound } from './sound'
import { GITHUB_URL, INSTALLER_URL } from './release'

export function SoundToggle({ withLabel = false }: { withLabel?: boolean }) {
  const { enabled, toggle } = useSound()

  return (
    <button
      type="button"
      className={`sound-toggle${enabled ? ' is-on' : ''}${withLabel ? ' has-label' : ''}`}
      onClick={toggle}
      aria-pressed={enabled}
      aria-label={enabled ? 'Turn sound off' : 'Turn sound on'}
    >
      {enabled ? <Volume2 size={15} aria-hidden="true" /> : <VolumeX size={15} aria-hidden="true" />}
      {withLabel && <span>Sound {enabled ? 'on' : 'off'}</span>}
      <span className="sound-bars" aria-hidden="true">
        <i />
        <i />
        <i />
      </span>
    </button>
  )
}

export default function SiteHeader() {
  const [scrolled, setScrolled] = useState(false)

  useEffect(() => {
    let frame = 0
    const read = () => {
      frame = 0
      setScrolled(window.scrollY > 24)
    }
    const onScroll = () => {
      if (!frame) frame = requestAnimationFrame(read)
    }
    read()
    window.addEventListener('scroll', onScroll, { passive: true })
    return () => {
      window.removeEventListener('scroll', onScroll)
      if (frame) cancelAnimationFrame(frame)
    }
  }, [])

  return (
    <header className={`site-header${scrolled ? ' is-scrolled' : ''}`}>
      <div className="header-inner">
        <a className="brand" href="#top" aria-label="Nodus home">
          <Image src="/nodus-mark.svg" alt="" width={26} height={26} priority />
          <span className="brand-name">nodus</span>
          <span className="brand-note">local notes</span>
        </a>

        <nav className="main-nav" aria-label="Main navigation">
          <a href="#workspace">Workspace</a>
          <a href="#instruments">Instruments</a>
          <a href="#local-first">Local-first</a>
        </nav>

        <div className="header-actions">
          <SoundToggle />
          <a
            className="header-github"
            href={GITHUB_URL}
            target="_blank"
            rel="noreferrer"
            aria-label="Nodus on GitHub"
          >
            <Github size={15} aria-hidden="true" />
            <span>GitHub</span>
          </a>
          <a className="header-download" href={INSTALLER_URL}>
            <span>Download</span>
            <ArrowDownRight size={14} aria-hidden="true" />
          </a>
        </div>
      </div>
      <span className="scroll-progress" aria-hidden="true" />
    </header>
  )
}
