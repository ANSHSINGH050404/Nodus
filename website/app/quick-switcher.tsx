'use client'

import { useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from 'react'
import { CornerDownLeft, FileText, Search } from 'lucide-react'
import { useSound } from './sound'
import { VAULT_FEATURED, VAULT_NEIGHBORS, VAULT_NOTES } from './vault'

const DEMO_NOTES = VAULT_FEATURED.map((id) =>
  VAULT_NOTES.find((note) => note.id === id),
).filter((note): note is (typeof VAULT_NOTES)[number] => Boolean(note))

const NOTE_MAP = new Map(VAULT_NOTES.map((note) => [note.id, note]))

function highlight(text: string, query: string): ReactNode {
  if (!query) return text
  const index = text.toLowerCase().indexOf(query.toLowerCase())
  if (index < 0) return text
  return (
    <>
      {text.slice(0, index)}
      <mark>{text.slice(index, index + query.length)}</mark>
      {text.slice(index + query.length)}
    </>
  )
}

export default function QuickSwitcher() {
  const [query, setQuery] = useState('')
  const [activeIndex, setActiveIndex] = useState(0)
  const [openedId, setOpenedId] = useState<string | null>(null)
  const inputRef = useRef<HTMLInputElement>(null)
  const { play } = useSound()

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase()
    if (!needle) return DEMO_NOTES
    return DEMO_NOTES.filter(
      (note) =>
        note.title.toLowerCase().includes(needle) ||
        note.tag.toLowerCase().includes(needle) ||
        note.excerpt.toLowerCase().includes(needle),
    )
  }, [query])

  const opened = openedId ? NOTE_MAP.get(openedId) : null
  const openedLinks = openedId
    ? Array.from(VAULT_NEIGHBORS[openedId] ?? [])
        .map((id) => NOTE_MAP.get(id))
        .filter((note): note is (typeof VAULT_NOTES)[number] => Boolean(note))
        .slice(0, 3)
    : []

  const openNote = (id: string) => {
    setOpenedId(id)
    play('link', { freq: 523.25, gain: 0.8 })
  }

  const closeNote = () => {
    setOpenedId(null)
    play('close', { freq: 440, gain: 0.5 })
    window.requestAnimationFrame(() => inputRef.current?.focus())
  }

  const onKeyDown = (event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === 'ArrowDown') {
      event.preventDefault()
      setActiveIndex((current) =>
        filtered.length ? (current + 1) % filtered.length : 0,
      )
      play('tick', { gain: 0.65, pan: 0.2 })
    } else if (event.key === 'ArrowUp') {
      event.preventDefault()
      setActiveIndex((current) =>
        filtered.length ? (current - 1 + filtered.length) % filtered.length : 0,
      )
      play('tick', { gain: 0.65, pan: -0.2 })
    } else if (event.key === 'Enter') {
      event.preventDefault()
      const note = filtered[activeIndex]
      if (note) openNote(note.id)
    } else if (event.key === 'Escape') {
      setQuery('')
      setActiveIndex(0)
      play('close', { freq: 330, gain: 0.4 })
      inputRef.current?.blur()
    }
  }

  return (
    <div className="switcher-shell">
      <div className="switcher-topbar">
        <span className="switcher-label">QUICK SWITCHER</span>
        <span className="switcher-keys">
          <kbd>CTRL</kbd>
          <kbd>P</kbd>
        </span>
      </div>

      {opened ? (
        <div className="switcher-opened">
          <div className="opened-path">
            <span>field-notes / {opened.id}.md</span>
            <button type="button" onClick={closeNote}>
              ESC
            </button>
          </div>
          <h4>{opened.title}</h4>
          <p>{opened.excerpt}</p>
          <div className="opened-links">
            <span className="opened-links-label">LINKED NOTES</span>
            {openedLinks.map((note) => (
              <span className="opened-link" key={note.id}>
                <i aria-hidden="true" />
                {note.title}
              </span>
            ))}
          </div>
          <button type="button" className="opened-back" onClick={closeNote}>
            <CornerDownLeft size={13} aria-hidden="true" />
            Back to the switcher
          </button>
        </div>
      ) : (
        <>
          <label className="switcher-input-wrap">
            <Search size={15} aria-hidden="true" />
            <input
              ref={inputRef}
              className="switcher-input"
              value={query}
              onChange={(event) => {
                setQuery(event.target.value)
                setActiveIndex(0)
                play('tick', { gain: 0.7, pan: 0.1 })
              }}
              onKeyDown={onKeyDown}
              placeholder="Jump to a note…"
              role="combobox"
              aria-expanded="true"
              aria-controls="switcher-results"
              aria-activedescendant={
                filtered[activeIndex] ? `switcher-${filtered[activeIndex].id}` : undefined
              }
              aria-autocomplete="list"
              spellCheck={false}
            />
            <span className="switcher-esc">ESC</span>
          </label>

          <div
            className="switcher-results"
            id="switcher-results"
            role="listbox"
            aria-label="Sample notes"
          >
            {filtered.length === 0 && (
              <div className="switcher-empty">
                <span>No notes found.</span>
                <span>Try “ideas”, “craft”, or “reading”.</span>
              </div>
            )}
            {filtered.map((note, index) => (
              <div
                key={note.id}
                id={`switcher-${note.id}`}
                role="option"
                aria-selected={index === activeIndex}
                className={`switcher-row${index === activeIndex ? ' is-active' : ''}`}
                onMouseEnter={() => setActiveIndex(index)}
                onMouseDown={(event) => event.preventDefault()}
                onClick={() => openNote(note.id)}
              >
                <FileText size={14} aria-hidden="true" />
                <span className="switcher-title">{highlight(note.title, query)}</span>
                <span className="switcher-tag">#{note.tag}</span>
                <span className="switcher-enter" aria-hidden="true">
                  ↵
                </span>
              </div>
            ))}
          </div>

          <div className="switcher-footer">
            <span>
              <kbd>↑</kbd>
              <kbd>↓</kbd> navigate
            </span>
            <span>
              <kbd>↵</kbd> open
            </span>
            <span className="switcher-count">
              {filtered.length} {filtered.length === 1 ? 'note' : 'notes'}
            </span>
          </div>
        </>
      )}
    </div>
  )
}
