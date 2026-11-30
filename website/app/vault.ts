/**
 * A small sample vault shared by the hero graph and the graph card.
 * Positions are normalized so the same constellation reads well at any size.
 */

export type VaultNote = {
  id: string
  title: string
  excerpt: string
  tag: string
  x: number
  y: number
  radius: number
  tone: number
}

export const VAULT_NOTES: VaultNote[] = [
  {
    id: 'ideas',
    title: 'Ideas worth following',
    excerpt:
      'The best ideas rarely arrive alone. They connect to what we have read, the questions we carry, and the conversations that stay with us.',
    tag: 'ideas',
    x: 0.47,
    y: 0.5,
    radius: 6.5,
    tone: 261.63,
  },
  {
    id: 'writing',
    title: 'On writing',
    excerpt:
      'Writing is thinking with the door closed. Editing is thinking with the door open.',
    tag: 'craft',
    x: 0.58,
    y: 0.26,
    radius: 5.5,
    tone: 392,
  },
  {
    id: 'noticing',
    title: 'The art of noticing',
    excerpt:
      'Attention is a practice. Small details, kept close, become the raw material for everything else.',
    tag: 'attention',
    x: 0.3,
    y: 0.37,
    radius: 5,
    tone: 329.63,
  },
  {
    id: 'reading',
    title: 'Reading notes',
    excerpt:
      'Books to return to, lines underlined, and the thoughts they left behind.',
    tag: 'reading',
    x: 0.22,
    y: 0.62,
    radius: 5,
    tone: 293.66,
  },
  {
    id: 'graph',
    title: 'Graph view',
    excerpt:
      'Zoom out until the shape of your thinking appears. Every note is a point of return.',
    tag: 'method',
    x: 0.73,
    y: 0.43,
    radius: 5.5,
    tone: 440,
  },
  {
    id: 'links',
    title: 'Links',
    excerpt:
      'A link is a small promise: this thought is not finished on its own.',
    tag: 'method',
    x: 0.55,
    y: 0.65,
    radius: 4.5,
    tone: 523.25,
  },
  {
    id: 'systems',
    title: 'Small systems, big change',
    excerpt:
      'A modest habit, repeated, outgrows a dramatic plan abandoned in a week.',
    tag: 'systems',
    x: 0.68,
    y: 0.23,
    radius: 4,
    tone: 587.33,
  },
  {
    id: 'memory',
    title: 'Memory palace',
    excerpt:
      'Rooms for the things worth keeping. Walk through them often.',
    tag: 'attention',
    x: 0.39,
    y: 0.15,
    radius: 3.5,
    tone: 659.25,
  },
  {
    id: 'attention',
    title: 'Attention',
    excerpt:
      'What you look at shapes what you can think. Protect the quiet hours.',
    tag: 'attention',
    x: 0.16,
    y: 0.45,
    radius: 3.5,
    tone: 783.99,
  },
  {
    id: 'slow',
    title: 'Slow software',
    excerpt:
      'Tools should wait for you. Calm interfaces make room for better questions.',
    tag: 'craft',
    x: 0.84,
    y: 0.59,
    radius: 3.5,
    tone: 440,
  },
  {
    id: 'taste',
    title: 'Taste',
    excerpt:
      'Taste is a thousand small decisions, made slowly and in public.',
    tag: 'craft',
    x: 0.74,
    y: 0.72,
    radius: 3,
    tone: 523.25,
  },
  {
    id: 'questions',
    title: 'Open questions',
    excerpt:
      'The questions you keep asking are the shape of your work.',
    tag: 'method',
    x: 0.4,
    y: 0.81,
    radius: 4,
    tone: 392,
  },
  {
    id: 'tools',
    title: 'Tools for thought',
    excerpt:
      'The best tool disappears into the act of thinking.',
    tag: 'method',
    x: 0.89,
    y: 0.36,
    radius: 3,
    tone: 659.25,
  },
  {
    id: 'garden',
    title: 'Digital garden',
    excerpt:
      'Notes that grow in public, tended a little at a time.',
    tag: 'method',
    x: 0.62,
    y: 0.84,
    radius: 3.5,
    tone: 587.33,
  },
  {
    id: 'serendipity',
    title: 'Serendipity',
    excerpt:
      'Make room for the accidental encounter. Keep old notes where you can find them.',
    tag: 'attention',
    x: 0.1,
    y: 0.72,
    radius: 3,
    tone: 329.63,
  },
  {
    id: 'constraints',
    title: 'Constraints',
    excerpt:
      'Limits are not the opposite of freedom. They are its frame.',
    tag: 'craft',
    x: 0.79,
    y: 0.12,
    radius: 3,
    tone: 783.99,
  },
  {
    id: 'craft',
    title: 'Craft',
    excerpt:
      'Do the small thing carefully. Then do it again.',
    tag: 'craft',
    x: 0.89,
    y: 0.73,
    radius: 3,
    tone: 293.66,
  },
  {
    id: 'depth',
    title: 'Deep work',
    excerpt:
      'One hour of undivided attention beats a day of interruptions.',
    tag: 'attention',
    x: 0.54,
    y: 0.92,
    radius: 2.8,
    tone: 523.25,
  },
  {
    id: 'commonplace',
    title: 'Commonplace book',
    excerpt:
      'A ledger of borrowed wisdom, kept in your own hand.',
    tag: 'reading',
    x: 0.26,
    y: 0.83,
    radius: 3,
    tone: 261.63,
  },
  {
    id: 'metaphor',
    title: 'Metaphor',
    excerpt:
      'We think in comparisons. Choose them deliberately.',
    tag: 'craft',
    x: 0.91,
    y: 0.51,
    radius: 2.8,
    tone: 587.33,
  },
  {
    id: 'emergence',
    title: 'Emergence',
    excerpt:
      'Simple rules, repeated, make complex shapes.',
    tag: 'systems',
    x: 0.66,
    y: 0.52,
    radius: 3,
    tone: 392,
  },
  {
    id: 'borges',
    title: 'Borges',
    excerpt:
      'The library is infinite; the index is the art.',
    tag: 'reading',
    x: 0.14,
    y: 0.26,
    radius: 3,
    tone: 440,
  },
  {
    id: 'calvino',
    title: 'Calvino',
    excerpt:
      'Cities are made of relationships, not buildings.',
    tag: 'reading',
    x: 0.08,
    y: 0.56,
    radius: 2.8,
    tone: 329.63,
  },
  {
    id: 'index',
    title: 'The index',
    excerpt:
      'An index is a map of where a book has been thinking.',
    tag: 'method',
    x: 0.5,
    y: 0.36,
    radius: 3.2,
    tone: 659.25,
  },
]

export const VAULT_EDGES: Array<[string, string]> = [
  ['ideas', 'noticing'],
  ['ideas', 'systems'],
  ['ideas', 'links'],
  ['ideas', 'writing'],
  ['ideas', 'questions'],
  ['ideas', 'garden'],
  ['ideas', 'index'],
  ['noticing', 'attention'],
  ['noticing', 'serendipity'],
  ['noticing', 'commonplace'],
  ['noticing', 'index'],
  ['writing', 'systems'],
  ['writing', 'constraints'],
  ['writing', 'metaphor'],
  ['writing', 'index'],
  ['reading', 'commonplace'],
  ['reading', 'borges'],
  ['reading', 'calvino'],
  ['reading', 'memory'],
  ['graph', 'links'],
  ['graph', 'emergence'],
  ['graph', 'index'],
  ['graph', 'serendipity'],
  ['graph', 'tools'],
  ['links', 'index'],
  ['links', 'emergence'],
  ['systems', 'craft'],
  ['systems', 'constraints'],
  ['systems', 'emergence'],
  ['memory', 'borges'],
  ['memory', 'commonplace'],
  ['memory', 'index'],
  ['attention', 'depth'],
  ['attention', 'slow'],
  ['slow', 'tools'],
  ['slow', 'craft'],
  ['taste', 'craft'],
  ['taste', 'metaphor'],
  ['questions', 'tools'],
  ['questions', 'depth'],
  ['tools', 'depth'],
  ['garden', 'emergence'],
  ['constraints', 'craft'],
  ['depth', 'index'],
  ['metaphor', 'emergence'],
  ['calvino', 'metaphor'],
  ['emergence', 'systems'],
  ['commonplace', 'index'],
]

export const VAULT_FEATURED = [
  'ideas',
  'noticing',
  'writing',
  'graph',
  'reading',
  'questions',
  'links',
  'garden',
  'slow',
]

export const vaultDegrees = VAULT_NOTES.reduce<Record<string, number>>(
  (degrees, note) => {
    degrees[note.id] = 0
    return degrees
  },
  {},
)

for (const [from, to] of VAULT_EDGES) {
  vaultDegrees[from] = (vaultDegrees[from] ?? 0) + 1
  vaultDegrees[to] = (vaultDegrees[to] ?? 0) + 1
}

export const VAULT_NEIGHBORS = VAULT_NOTES.reduce<
  Record<string, Set<string>>
>((map, note) => {
  map[note.id] = new Set()
  return map
}, {})

for (const [from, to] of VAULT_EDGES) {
  VAULT_NEIGHBORS[from]?.add(to)
  VAULT_NEIGHBORS[to]?.add(from)
}
