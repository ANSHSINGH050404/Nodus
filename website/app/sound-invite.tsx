'use client'

import { useSound } from './sound'

export default function SoundInvite() {
  const { enabled, toggle } = useSound()

  return (
    <button
      type="button"
      className={`sound-invite${enabled ? ' is-on' : ''}`}
      onClick={toggle}
      aria-pressed={enabled}
    >
      <span className="sound-invite-eq" aria-hidden="true">
        <i />
        <i />
        <i />
        <i />
      </span>
      <span className="sound-invite-copy">
        <strong>{enabled ? 'Sound on' : 'Sound off'}</strong>
        <span>
          {enabled
            ? 'The graph has a voice. Move through it.'
            : 'Turn it on. The graph has a quiet voice.'}
        </span>
      </span>
    </button>
  )
}
