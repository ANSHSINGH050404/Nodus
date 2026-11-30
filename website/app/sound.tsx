'use client'

import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'

export type SoundName =
  | 'pluck'
  | 'tick'
  | 'link'
  | 'press'
  | 'open'
  | 'close'
  | 'enable'
  | 'disable'

type PlayOptions = {
  freq?: number
  pan?: number
  gain?: number
}

type SoundContextValue = {
  enabled: boolean
  enable: () => void
  disable: () => void
  toggle: () => void
  play: (name: SoundName, options?: PlayOptions) => void
}

const SoundContext = createContext<SoundContextValue | null>(null)
const STORAGE_KEY = 'nodus-sound'

const clamp = (value: number, min: number, max: number) =>
  Math.max(min, Math.min(max, value))

/**
 * A tiny synthesized instrument. Everything is generated in Web Audio, so the
 * site carries no audio files and every note can have its own pitch.
 */
class NodusAudio {
  private ctx: AudioContext | null = null
  private master: GainNode | null = null
  private wet: GainNode | null = null
  private noise: AudioBuffer | null = null

  init() {
    if (this.ctx) {
      if (this.ctx.state === 'suspended') void this.ctx.resume().catch(() => {})
      return this.ctx
    }

    const Ctor =
      window.AudioContext ??
      (window as unknown as { webkitAudioContext?: typeof AudioContext })
        .webkitAudioContext
    if (!Ctor) return null

    const ctx = new Ctor()
    const master = ctx.createGain()
    master.gain.value = 0.62

    const compressor = ctx.createDynamicsCompressor()
    compressor.threshold.value = -20
    compressor.knee.value = 24
    compressor.ratio.value = 3
    compressor.attack.value = 0.004
    compressor.release.value = 0.25

    master.connect(compressor).connect(ctx.destination)

    // A short, soft room so plucks feel like they are in a space, not a browser.
    const reverb = ctx.createConvolver()
    reverb.buffer = this.makeImpulse(ctx)
    const wet = ctx.createGain()
    wet.gain.value = 0.24
    wet.connect(reverb).connect(master)

    this.ctx = ctx
    this.master = master
    this.wet = wet
    void ctx.resume().catch(() => {})
    return ctx
  }

  private makeImpulse(ctx: AudioContext) {
    const seconds = 1.7
    const length = Math.floor(ctx.sampleRate * seconds)
    const buffer = ctx.createBuffer(2, length, ctx.sampleRate)
    for (let channel = 0; channel < 2; channel += 1) {
      const data = buffer.getChannelData(channel)
      for (let i = 0; i < length; i += 1) {
        const decay = Math.pow(1 - i / length, 3.4)
        data[i] = (Math.random() * 2 - 1) * decay
      }
    }
    return buffer
  }

  private noiseBuffer(ctx: AudioContext) {
    if (this.noise) return this.noise
    const length = Math.floor(ctx.sampleRate * 0.12)
    const buffer = ctx.createBuffer(1, length, ctx.sampleRate)
    const data = buffer.getChannelData(0)
    for (let i = 0; i < length; i += 1) {
      data[i] = (Math.random() * 2 - 1) * Math.exp(-i / (ctx.sampleRate * 0.018))
    }
    this.noise = buffer
    return buffer
  }

  private canPlay() {
    if (typeof window === 'undefined') return false
    const ctx = this.init()
    return Boolean(ctx && this.master)
  }

  pluck(freq = 440, pan = 0, gain = 1, delay = 0) {
    if (!this.canPlay() || !this.ctx || !this.master || !this.wet) return
    const ctx = this.ctx
    const t = ctx.currentTime + delay
    const level = 0.16 * clamp(gain, 0, 2)

    const envelope = ctx.createGain()
    envelope.gain.setValueAtTime(0.0001, t)
    envelope.gain.linearRampToValueAtTime(level, t + 0.008)
    envelope.gain.exponentialRampToValueAtTime(0.0001, t + 1.15)

    const filter = ctx.createBiquadFilter()
    filter.type = 'lowpass'
    filter.frequency.setValueAtTime(5200, t)
    filter.frequency.exponentialRampToValueAtTime(760, t + 1)

    const panner = ctx.createStereoPanner()
    panner.pan.value = clamp(pan, -1, 1)

    envelope.connect(filter).connect(panner)
    panner.connect(this.master)
    panner.connect(this.wet)

    const fundamental = ctx.createOscillator()
    fundamental.type = 'triangle'
    fundamental.frequency.value = freq
    fundamental.detune.value = -3

    const shimmer = ctx.createOscillator()
    shimmer.type = 'sine'
    shimmer.frequency.value = freq * 2.004
    const shimmerGain = ctx.createGain()
    shimmerGain.gain.value = 0.16

    fundamental.connect(envelope)
    shimmer.connect(shimmerGain).connect(envelope)

    fundamental.start(t)
    shimmer.start(t)
    fundamental.stop(t + 1.2)
    shimmer.stop(t + 1.2)
  }

  tick(gain = 1, pan = 0, delay = 0) {
    if (!this.canPlay() || !this.ctx || !this.master || !this.wet) return
    const ctx = this.ctx
    const t = ctx.currentTime + delay

    const source = ctx.createBufferSource()
    source.buffer = this.noiseBuffer(ctx)
    const highpass = ctx.createBiquadFilter()
    highpass.type = 'highpass'
    highpass.frequency.value = 1900
    const envelope = ctx.createGain()
    const level = 0.045 * clamp(gain, 0, 2)
    envelope.gain.setValueAtTime(level, t)
    envelope.gain.exponentialRampToValueAtTime(0.0001, t + 0.06)
    const panner = ctx.createStereoPanner()
    panner.pan.value = clamp(pan, -1, 1)

    source.connect(highpass).connect(envelope).connect(panner)
    panner.connect(this.master)
    panner.connect(this.wet)
    source.start(t)
    source.stop(t + 0.08)
  }

  link(freq = 523.25, pan = 0) {
    this.pluck(freq, pan, 0.78)
    this.pluck(freq * 1.5, pan * 0.7, 0.52, 0.085)
  }

  press() {
    if (!this.canPlay() || !this.ctx || !this.master || !this.wet) return
    const ctx = this.ctx
    const t = ctx.currentTime

    const osc = ctx.createOscillator()
    osc.type = 'sine'
    osc.frequency.setValueAtTime(150, t)
    osc.frequency.exponentialRampToValueAtTime(58, t + 0.18)
    const envelope = ctx.createGain()
    envelope.gain.setValueAtTime(0.14, t)
    envelope.gain.exponentialRampToValueAtTime(0.0001, t + 0.22)
    osc.connect(envelope).connect(this.master)
    envelope.connect(this.wet)
    osc.start(t)
    osc.stop(t + 0.24)

    this.tick(0.7, 0, 0.002)
  }

  enable() {
    const notes = [392, 493.88, 587.33, 783.99]
    notes.forEach((freq, index) => {
      this.pluck(freq, -0.18 + index * 0.12, 0.62, index * 0.07)
    })
  }

  disable() {
    const notes = [523.25, 392, 329.63]
    notes.forEach((freq, index) => {
      this.pluck(freq, 0.12 - index * 0.08, 0.4, index * 0.06)
    })
  }

  suspend() {
    if (this.ctx?.state === 'running') void this.ctx.suspend().catch(() => {})
  }

  resume() {
    if (this.ctx?.state === 'suspended') void this.ctx.resume().catch(() => {})
  }
}

export function SoundProvider({ children }: { children: ReactNode }) {
  const [enabled, setEnabled] = useState(false)
  const enabledRef = useRef(false)
  const engine = useMemo(() => new NodusAudio(), [])

  useEffect(() => {
    let stored = false
    try {
      stored = window.localStorage.getItem(STORAGE_KEY) === 'on'
    } catch {
      stored = false
    }
    if (!stored) return
    enabledRef.current = true
    // localStorage is read after mount so the server-rendered toggle starts off.
    // eslint-disable-next-line react-hooks/set-state-in-effect
    setEnabled(true)

    // The context can only start after a gesture. Arm it at the first one.
    const wake = () => {
      engine.init()
      window.removeEventListener('pointerdown', wake)
      window.removeEventListener('keydown', wake)
    }
    window.addEventListener('pointerdown', wake, { once: true })
    window.addEventListener('keydown', wake, { once: true })
    return () => {
      window.removeEventListener('pointerdown', wake)
      window.removeEventListener('keydown', wake)
    }
  }, [engine])

  useEffect(() => {
    const onVisibility = () => {
      if (!enabledRef.current) return
      if (document.hidden) engine.suspend()
      else engine.resume()
    }
    document.addEventListener('visibilitychange', onVisibility)
    return () => document.removeEventListener('visibilitychange', onVisibility)
  }, [engine])

  const enable = useCallback(() => {
    if (enabledRef.current) return
    enabledRef.current = true
    setEnabled(true)
    try {
      window.localStorage.setItem(STORAGE_KEY, 'on')
    } catch {
      /* Private mode: sound still works for this visit. */
    }
    engine.init()
    engine.enable()
  }, [engine])

  const disable = useCallback(() => {
    if (!enabledRef.current) return
    enabledRef.current = false
    setEnabled(false)
    try {
      window.localStorage.setItem(STORAGE_KEY, 'off')
    } catch {
      /* Ignore. */
    }
    engine.disable()
  }, [engine])

  const toggle = useCallback(() => {
    if (enabledRef.current) disable()
    else enable()
  }, [disable, enable])

  const play = useCallback(
    (name: SoundName, options: PlayOptions = {}) => {
      if (!enabledRef.current || typeof window === 'undefined') return
      const { freq = 440, pan = 0, gain = 1 } = options
      try {
        switch (name) {
          case 'pluck':
            engine.pluck(freq, pan, gain)
            break
          case 'tick':
            engine.tick(gain, pan)
            break
          case 'link':
            engine.link(freq, pan)
            break
          case 'press':
            engine.press()
            break
          case 'open':
            engine.pluck(freq, pan, 0.7)
            break
          case 'close':
            engine.pluck(freq * 0.75, pan, 0.48)
            break
          case 'enable':
            engine.enable()
            break
          case 'disable':
            engine.disable()
            break
        }
      } catch {
        /* Audio is an enhancement, never a dependency. */
      }
    },
    [engine],
  )

  const value = useMemo<SoundContextValue>(
    () => ({ enabled, enable, disable, toggle, play }),
    [disable, enable, enabled, play, toggle],
  )

  return <SoundContext.Provider value={value}>{children}</SoundContext.Provider>
}

export function useSound() {
  const context = useContext(SoundContext)
  if (!context) throw new Error('useSound must be used inside SoundProvider')
  return context
}
