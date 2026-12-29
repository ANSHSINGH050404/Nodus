'use client'

import { useEffect, useRef, useState } from 'react'
import { useSound } from './sound'
import {
  VAULT_EDGES,
  VAULT_FEATURED,
  VAULT_NEIGHBORS,
  VAULT_NOTES,
  vaultDegrees,
} from './vault'

const NOTE_BY_ID = new Map(VAULT_NOTES.map((note) => [note.id, note]))
const HUB_LABELS = new Set(['ideas', 'writing', 'graph', 'reading'])
const PENTATONIC_PAN = (x: number) => x * 2 - 1

type SimNode = {
  id: string
  title: string
  x: number
  y: number
  baseX: number
  baseY: number
  radius: number
  phase: number
  heat: number
}

export default function GraphField() {
  const wrapRef = useRef<HTMLDivElement>(null)
  const canvasRef = useRef<HTMLCanvasElement>(null)
  const [activeId, setActiveId] = useState(VAULT_FEATURED[0])
  const [pinnedId, setPinnedId] = useState<string | null>(null)
  const activeRef = useRef(activeId)
  const pinnedRef = useRef<string | null>(null)
  const lastSoundAt = useRef(0)
  const { enabled, play } = useSound()

  const active = NOTE_BY_ID.get(activeId) ?? VAULT_NOTES[0]
  const activeIndex = Math.max(
    0,
    VAULT_NOTES.findIndex((note) => note.id === active.id),
  )
  const degree = vaultDegrees[active.id] ?? 0

  useEffect(() => {
    const wrap = wrapRef.current
    const canvas = canvasRef.current
    if (!wrap || !canvas) return
    const ctx = canvas.getContext('2d')
    if (!ctx) return

    const reducedMotion = window.matchMedia(
      '(prefers-reduced-motion: reduce)',
    ).matches
    const monoFont =
      getComputedStyle(document.documentElement)
        .getPropertyValue('--font-geist-mono')
        .trim() || 'ui-monospace, SFMono-Regular, Consolas, monospace'

    let width = 1
    let height = 1
    let dpr = 1
    let raf = 0
    let last = performance.now()
    let elapsed = 0
    let hoverId: string | null = null
    let inView = true
    let interacted = false
    let tourIndex = 0
    let nextTour = performance.now() + 2400
    const pointer = { x: -999, y: -999, inside: false }

    const nodes: SimNode[] = VAULT_NOTES.map((note, index) => ({
      id: note.id,
      title: note.title,
      x: 0,
      y: 0,
      baseX: 0,
      baseY: 0,
      radius: note.radius,
      phase: index * 1.37,
      heat: note.id === activeRef.current ? 1 : 0,
    }))
    const byId = new Map(nodes.map((node) => [node.id, node]))

    let seed = 19
    const random = () => {
      seed = (seed * 16807) % 2147483647
      return seed / 2147483647
    }
    const dust = Array.from({ length: 44 }, () => ({
      x: random(),
      y: random(),
      size: 0.4 + random() * 1.1,
      phase: random() * Math.PI * 2,
    }))

    const layout = () => {
      const padX = width < 520 ? 22 : 38
      const padY = height < 320 ? 20 : 30
      const usableW = Math.max(1, width - padX * 2)
      const usableH = Math.max(1, height - padY * 2)
      for (const node of nodes) {
        const source = NOTE_BY_ID.get(node.id)
        if (!source) continue
        node.baseX = padX + source.x * usableW
        node.baseY = padY + source.y * usableH
        node.x = node.baseX
        node.y = node.baseY
      }
    }

    const resize = () => {
      const rect = wrap.getBoundingClientRect()
      width = Math.max(1, rect.width)
      height = Math.max(1, rect.height)
      dpr = Math.min(window.devicePixelRatio || 1, 2)
      canvas.width = Math.round(width * dpr)
      canvas.height = Math.round(height * dpr)
      canvas.style.width = `${width}px`
      canvas.style.height = `${height}px`
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0)
      layout()
    }

    const activate = (id: string) => {
      if (activeRef.current === id) return
      activeRef.current = id
      setActiveId(id)
    }

    const hitTest = (x: number, y: number) => {
      let best: SimNode | null = null
      let bestDistance = 30
      for (const node of nodes) {
        const distance = Math.hypot(node.x - x, node.y - y)
        const threshold = Math.max(24, node.radius * 4.2)
        if (distance < Math.min(bestDistance, threshold)) {
          best = node
          bestDistance = distance
        }
      }
      return best?.id ?? null
    }

    const onPointerMove = (event: PointerEvent) => {
      const rect = canvas.getBoundingClientRect()
      pointer.x = event.clientX - rect.left
      pointer.y = event.clientY - rect.top
      pointer.inside = true
      const next = hitTest(pointer.x, pointer.y)
      if (next !== hoverId) {
        hoverId = next
        canvas.style.cursor = next ? 'pointer' : 'default'
        if (next) {
          interacted = true
          if (!pinnedRef.current) activate(next)
        }
      }
    }

    const onPointerLeave = () => {
      pointer.inside = false
      pointer.x = -999
      pointer.y = -999
      hoverId = null
      canvas.style.cursor = 'default'
    }

    const onPointerDown = (event: PointerEvent) => {
      if (event.button !== 0) return
      const rect = canvas.getBoundingClientRect()
      const x = event.clientX - rect.left
      const y = event.clientY - rect.top
      const hit = hitTest(x, y)
      interacted = true
      if (hit) {
        activate(hit)
        const next = pinnedRef.current === hit ? null : hit
        pinnedRef.current = next
        setPinnedId(next)
      } else if (pinnedRef.current) {
        pinnedRef.current = null
        setPinnedId(null)
      }
    }

    const onKeyDown = (event: KeyboardEvent) => {
      const ids = VAULT_NOTES.map((note) => note.id)
      const current = ids.indexOf(activeRef.current)
      let next: string | null = null
      if (event.key === 'ArrowRight' || event.key === 'ArrowDown') {
        next = ids[(current + 1) % ids.length]
      } else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') {
        next = ids[(current - 1 + ids.length) % ids.length]
      } else if (event.key === 'Enter' || event.key === ' ') {
        event.preventDefault()
        interacted = true
        const pin = pinnedRef.current === activeRef.current ? null : activeRef.current
        pinnedRef.current = pin
        setPinnedId(pin)
        return
      } else if (event.key === 'Escape') {
        pinnedRef.current = null
        setPinnedId(null)
        return
      } else {
        return
      }
      event.preventDefault()
      interacted = true
      if (next) activate(next)
    }

    const onVisibility = () => {
      if (!document.hidden) last = performance.now()
    }

    const draw = (now: number) => {
      // A queued frame can predate effect startup or a visibility reset.
      const delta = Math.max(0, Math.min(48, now - last))
      last = now

      if (inView && !document.hidden) {
        elapsed += delta

        if (
          !interacted &&
          !pinnedRef.current &&
          !pointer.inside &&
          now > nextTour
        ) {
          tourIndex = (tourIndex + 1) % VAULT_FEATURED.length
          activate(VAULT_FEATURED[tourIndex])
          nextTour = now + 3900
        }

        const currentId = activeRef.current
        const neighborSet = VAULT_NEIGHBORS[currentId] ?? new Set<string>()
        const ease = 1 - Math.exp(-delta * 0.009)

        for (const node of nodes) {
          const target =
            node.id === currentId ? 1 : neighborSet.has(node.id) ? 0.34 : 0
          node.heat += (target - node.heat) * ease

          const driftX = reducedMotion
            ? 0
            : Math.sin(elapsed * 0.00034 + node.phase) * 4
          const driftY = reducedMotion
            ? 0
            : Math.cos(elapsed * 0.00029 + node.phase * 1.7) * 4.4
          node.x = node.baseX + driftX
          node.y = node.baseY + driftY

          if (pointer.inside) {
            const dx = node.x - pointer.x
            const dy = node.y - pointer.y
            const distance = Math.hypot(dx, dy)
            if (distance < 132 && distance > 0.01) {
              const push = (1 - distance / 132) * 7
              node.x += (dx / distance) * push
              node.y += (dy / distance) * push
            }
          }
        }

        ctx.clearRect(0, 0, width, height)

        // Ambient dust, kept almost beneath notice.
        for (const speck of dust) {
          const twinkle = reducedMotion
            ? 0.12
            : 0.08 + 0.06 * Math.sin(elapsed * 0.0011 + speck.phase)
          ctx.beginPath()
          ctx.arc(speck.x * width, speck.y * height, speck.size, 0, Math.PI * 2)
          ctx.fillStyle = `rgba(242, 238, 227, ${twinkle})`
          ctx.fill()
        }

        // Links first, so the notes sit on top of their own threads.
        for (let index = 0; index < VAULT_EDGES.length; index += 1) {
          const [fromId, toId] = VAULT_EDGES[index]
          const from = byId.get(fromId)
          const to = byId.get(toId)
          if (!from || !to) continue
          const heat = Math.max(from.heat, to.heat)
          const dx = to.x - from.x
          const dy = to.y - from.y
          const length = Math.hypot(dx, dy) || 1
          const bend = ((index % 5) - 2) * 5
          const cx = (from.x + to.x) / 2 - (dy / length) * bend
          const cy = (from.y + to.y) / 2 + (dx / length) * bend

          ctx.beginPath()
          ctx.moveTo(from.x, from.y)
          ctx.quadraticCurveTo(cx, cy, to.x, to.y)
          ctx.lineWidth = heat > 0.4 ? 1.15 : 1
          ctx.strokeStyle =
            heat > 0.04
              ? `rgba(231, 165, 77, ${0.08 + heat * 0.46})`
              : 'rgba(242, 238, 227, 0.075)'
          ctx.stroke()
        }

        for (const node of nodes) {
          const note = NOTE_BY_ID.get(node.id)
          if (!note) continue
          const radius = node.radius + node.heat * 2.6

          if (node.heat > 0.02) {
            const halo = ctx.createRadialGradient(
              node.x,
              node.y,
              0,
              node.x,
              node.y,
              radius * 6.5,
            )
            halo.addColorStop(0, `rgba(231, 165, 77, ${0.24 * node.heat})`)
            halo.addColorStop(0.45, `rgba(231, 165, 77, ${0.08 * node.heat})`)
            halo.addColorStop(1, 'rgba(231, 165, 77, 0)')
            ctx.beginPath()
            ctx.arc(node.x, node.y, radius * 6.5, 0, Math.PI * 2)
            ctx.fillStyle = halo
            ctx.fill()
          }

          ctx.beginPath()
          ctx.arc(node.x, node.y, radius, 0, Math.PI * 2)
          if (node.heat > 0.02) {
            const warm = Math.round(242 - 11 * node.heat)
            const green = Math.round(238 - 73 * node.heat)
            const blue = Math.round(227 - 153 * node.heat)
            ctx.fillStyle = `rgba(${warm}, ${green}, ${blue}, ${
              0.58 + node.heat * 0.4
            })`
          } else {
            ctx.fillStyle = 'rgba(242, 238, 227, 0.52)'
          }
          ctx.fill()

          if (node.heat > 0.55) {
            ctx.beginPath()
            ctx.arc(node.x, node.y, radius + 5.5, 0, Math.PI * 2)
            ctx.strokeStyle = `rgba(231, 165, 77, ${(node.heat - 0.55) * 0.9})`
            ctx.lineWidth = 1
            ctx.stroke()
          }

          const showLabel = node.heat > 0.55 || HUB_LABELS.has(node.id)
          if (showLabel) {
            const label = node.title.length > 24 ? `${node.title.slice(0, 23)}…` : node.title
            ctx.font = `500 ${HUB_LABELS.has(node.id) ? 10 : 9.5}px ${monoFont}`
            ctx.textAlign = 'center'
            const above = node.y > 54
            ctx.textBaseline = above ? 'bottom' : 'top'
            const y = above ? node.y - radius - 9 : node.y + radius + 9
            ctx.fillStyle =
              node.heat > 0.12
                ? `rgba(242, 238, 227, ${0.55 + node.heat * 0.42})`
                : 'rgba(242, 238, 227, 0.34)'
            ctx.fillText(label, node.x, y)
          }
        }
      }

      raf = requestAnimationFrame(draw)
    }

    resize()
    const resizeObserver = new ResizeObserver(resize)
    resizeObserver.observe(wrap)

    const visibilityObserver = new IntersectionObserver(
      ([entry]) => {
        inView = entry.isIntersecting
      },
      { threshold: 0.05 },
    )
    visibilityObserver.observe(wrap)

    canvas.addEventListener('pointermove', onPointerMove)
    canvas.addEventListener('pointerleave', onPointerLeave)
    canvas.addEventListener('pointerdown', onPointerDown)
    canvas.addEventListener('keydown', onKeyDown)
    document.addEventListener('visibilitychange', onVisibility)
    raf = requestAnimationFrame(draw)

    return () => {
      cancelAnimationFrame(raf)
      resizeObserver.disconnect()
      visibilityObserver.disconnect()
      canvas.removeEventListener('pointermove', onPointerMove)
      canvas.removeEventListener('pointerleave', onPointerLeave)
      canvas.removeEventListener('pointerdown', onPointerDown)
      canvas.removeEventListener('keydown', onKeyDown)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [])

  useEffect(() => {
    if (!enabled || document.hidden) return
    const note = NOTE_BY_ID.get(activeId)
    if (!note) return
    const now = performance.now()
    if (now - lastSoundAt.current < 240) return
    lastSoundAt.current = now
    play('pluck', {
      freq: note.tone,
      pan: PENTATONIC_PAN(note.x),
      gain: 0.72,
    })
  }, [activeId, enabled, play])

  return (
    <div className="graph-field">
      <div className="graph-top">
        <div className="graph-top-left">
          <span className="live-dot" aria-hidden="true" />
          <span className="graph-live">LIVE GRAPH</span>
          <span className="graph-path">/ FIELD NOTES</span>
        </div>
        <div className="graph-count">
          {VAULT_NOTES.length} NOTES · {VAULT_EDGES.length} LINKS
        </div>
      </div>

      <div className="graph-canvas-wrap" ref={wrapRef}>
        <canvas
          ref={canvasRef}
          className="graph-canvas"
          tabIndex={0}
          role="img"
          aria-label="An interactive sample graph of linked notes. Use the arrow keys to move between notes, and Enter to pin one."
        />
        <span className="graph-hint">MOVE TO TRACE · CLICK TO PIN</span>
        <span className="graph-grain" aria-hidden="true" />
      </div>

      <div className={`graph-readout${pinnedId ? ' is-pinned' : ''}`}>
        <div className="readout-index">
          <span>
            NOTE {String(activeIndex + 1).padStart(2, '0')} / {VAULT_NOTES.length}
          </span>
          <span className="readout-state">
            <i aria-hidden="true" />
            {pinnedId ? 'PINNED' : 'TRACING'}
          </span>
        </div>
        <div className="readout-body" key={active.id}>
          <h3>{active.title}</h3>
          <p>{active.excerpt}</p>
          <div className="readout-meta">
            <span>{degree} LINKS</span>
            <span>#{active.tag}</span>
            <span className="readout-hint">
              {pinnedId ? 'CLICK GRAPH TO MOVE' : 'MOVE THE CURSOR'}
            </span>
          </div>
        </div>
      </div>
    </div>
  )
}
