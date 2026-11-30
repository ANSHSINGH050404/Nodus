'use client'

import { ArrowDown } from 'lucide-react'
import { useSound } from './sound'

export default function LinkCard() {
  const { play } = useSound()

  return (
    <div className="link-transform">
      <div className="link-raw">
        <div className="link-raw-bar">
          <span>IDEAS.MD</span>
          <span>PLAIN MARKDOWN</span>
        </div>
        <pre>
          <span className="tok-dim">The best ideas rarely arrive alone.</span>
          {'\n'}
          {'They connect to what we’ve read, and to\n'}
          <span className="tok-link">[[The art of noticing]]</span>
          {'.\n'}
          <span className="tok-comment"># A link is a small promise.</span>
        </pre>
      </div>

      <div className="link-transform-arrow" aria-hidden="true">
        <span />
        <ArrowDown size={13} />
        <span />
      </div>

      <div className="link-rendered">
        <div className="link-rendered-bar">
          <span>READING VIEW</span>
          <span>2 LINKS</span>
        </div>
        <p>
          The best ideas rarely arrive alone. They connect to what we’ve read, and to{' '}
          <span
            className="note-link"
            tabIndex={0}
            onMouseEnter={() => play('pluck', { freq: 587.33, gain: 0.55 })}
            onFocus={() => play('pluck', { freq: 587.33, gain: 0.55 })}
          >
            The art of noticing
          </span>
          .
        </p>
        <div className="link-popover" aria-hidden="true">
          <span className="link-popover-kicker">NOTE · 4 LINKS</span>
          <strong>The art of noticing</strong>
          <p>Attention is a practice. Small details become the raw material.</p>
        </div>
      </div>
    </div>
  )
}
