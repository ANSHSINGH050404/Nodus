import { VAULT_EDGES, VAULT_NOTES } from './vault'

const HUBS = new Set(['ideas', 'writing', 'graph', 'reading'])
const NOTE_MAP = new Map(VAULT_NOTES.map((note) => [note.id, note]))

const WIDTH = 640
const HEIGHT = 320

export default function GraphCard() {
  return (
    <div className="map-demo" aria-hidden="true">
      <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} className="map-svg">
        <defs>
          <radialGradient id="map-glow" cx="50%" cy="50%" r="50%">
            <stop offset="0%" stopColor="#e7a54d" stopOpacity="0.28" />
            <stop offset="100%" stopColor="#e7a54d" stopOpacity="0" />
          </radialGradient>
        </defs>

        <circle
          cx={NOTE_MAP.get('ideas')!.x * WIDTH}
          cy={NOTE_MAP.get('ideas')!.y * HEIGHT}
          r="92"
          fill="url(#map-glow)"
        />

        <g className="map-edges">
          {VAULT_EDGES.map(([fromId, toId], index) => {
            const from = NOTE_MAP.get(fromId)
            const to = NOTE_MAP.get(toId)
            if (!from || !to) return null
            return (
              <line
                key={`${fromId}-${toId}`}
                x1={from.x * WIDTH}
                y1={from.y * HEIGHT}
                x2={to.x * WIDTH}
                y2={to.y * HEIGHT}
                className={index % 7 === 0 ? 'is-warm' : undefined}
              />
            )
          })}
        </g>

        <g className="map-nodes">
          {VAULT_NOTES.map((note, index) => {
            const hub = HUBS.has(note.id)
            const radius = hub ? 4.4 : 2.5
            return (
              <g key={note.id} className={hub ? 'map-node is-hub' : 'map-node'}>
                <circle
                  className="map-halo"
                  cx={note.x * WIDTH}
                  cy={note.y * HEIGHT}
                  r={radius * 4.4}
                  style={{ animationDelay: `${index * 0.37}s` }}
                />
                <circle
                  className="map-dot"
                  cx={note.x * WIDTH}
                  cy={note.y * HEIGHT}
                  r={radius}
                />
              </g>
            )
          })}
        </g>

        <g className="map-labels">
          <text x={NOTE_MAP.get('ideas')!.x * WIDTH + 14} y={NOTE_MAP.get('ideas')!.y * HEIGHT + 4}>
            Ideas worth following
          </text>
          <text x={NOTE_MAP.get('writing')!.x * WIDTH + 12} y={NOTE_MAP.get('writing')!.y * HEIGHT + 4}>
            On writing
          </text>
          <text x={NOTE_MAP.get('graph')!.x * WIDTH + 12} y={NOTE_MAP.get('graph')!.y * HEIGHT + 4}>
            Graph view
          </text>
          <text
            x={NOTE_MAP.get('reading')!.x * WIDTH - 12}
            y={NOTE_MAP.get('reading')!.y * HEIGHT + 20}
            textAnchor="end"
          >
            Reading notes
          </text>
        </g>
      </svg>
      <span className="map-scan" />
    </div>
  )
}
