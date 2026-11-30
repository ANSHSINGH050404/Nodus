'use client'

import { FileText, Network } from 'lucide-react'
import { Collapse, Stage, Window, type Act } from '../stageshow'
import './product-stage.css'

function WorkspaceSidebar() {
  return <aside className="vault-sidebar"><div className="vault-name"><span className="vault-mark">N</span><span>Field Notes</span></div><div className="vault-nav-label">WORKSPACE</div><div className="vault-nav-item"><FileText size={13} /> All notes <span>24</span></div><div className="vault-nav-item"><Network className="mini-graph" size={13} /> Graph view</div><div className="vault-nav-label vault-nav-label-spaced">RECENT</div><div className="vault-recent active"><i />Ideas</div><div className="vault-recent"><i />Reading notes</div><div className="vault-recent"><i />Daily notes</div><div className="vault-sidebar-bottom"><span className="vault-status-dot" />All changes saved</div></aside>
}

type NoteMotion = { links: number; backlink: boolean }

const initial: NoteMotion = { links: 0, backlink: false }

async function tellNoteStory(act: Act<NoteMotion>) {
  await act.wait(1300)
  act.mark('first-link')
  await act.set({ links: 1 })
  await act.wait(1300)
  act.mark('second-link')
  await act.set({ links: 2 })
  await act.wait(1400)
  act.mark('backlink')
  await act.set({ backlink: true })
  await act.wait(3300)
  await act.set({ backlink: false })
  await act.wait(1000)
  await act.set({ links: 1 })
  await act.wait(1000)
  await act.set({ links: 0 })
  await act.wait(800)
}

function NoteCanvas({ motion }: { motion: NoteMotion }) {
  return <div className="note-canvas"><div className="note-path">Field Notes <span>/</span> Ideas</div><div className="note-date">THURSDAY, OCTOBER 24</div><h2>Ideas worth<br />following<span className="cursor-blink" /></h2><p className="note-lede">The best ideas rarely arrive alone.</p><p className="note-paragraph">They connect to things we’ve read, questions we’re carrying, and conversations that stay with us.</p><p className="note-paragraph">A few threads to follow:</p><Collapse open={motion.links >= 1}><div className="note-bullet"><span>↳</span><span>[[Small systems, big change]]</span></div></Collapse><Collapse open={motion.links >= 2}><div className="note-bullet"><span>↳</span><span>[[The art of noticing]]</span></div></Collapse><div className="note-bullet"><span>↳</span><span>[[Reading notes]]</span></div><div className="note-tags"><span>#ideas</span><span>#notes</span></div><Collapse open={motion.backlink} reveal="drop" className="backlink-fold"><div className="backlink-strip"><span>LINKED MENTIONS</span><div><span className="backlink-dot" /> Reading notes <span className="backlink-fragment">…ideas worth following…</span></div></div></Collapse></div>
}

export default function ProductStage() {
  return <Stage<NoteMotion> width={1280} height={560} compact={{ below: 740, width: 358, height: 460 }} theme="dark" fidelity="realistic" initial={initial} poster={{ links: 2, backlink: true }} script={tellNoteStory} className="nodus-stage">
    {(motion, _rect, layout) => <Window title="Ideas" sidebarWidth={layout === 'compact' ? 100 : 220} sidebar={layout === 'compact' ? undefined : <WorkspaceSidebar />} className="nodus-window"><div className="workspace-content"><NoteCanvas motion={motion} /></div></Window>}
  </Stage>
}
