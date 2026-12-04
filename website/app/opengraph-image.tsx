import { ImageResponse } from 'next/og'

export const alt = 'Nodus. Your knowledge, interconnected. Local-first Markdown notes.'
export const size = { width: 1200, height: 630 }
export const contentType = 'image/png'

export default function Image() {
  return new ImageResponse(
    <div style={{ background: '#080807', color: '#f2eee6', width: '100%', height: '100%', display: 'flex', flexDirection: 'column', justifyContent: 'center', padding: 90 }}>
      <div style={{ color: '#e8bd7a', fontSize: 28, letterSpacing: 8 }}>LOCAL NOTES. CONNECTED THOUGHTS.</div>
      <div style={{ fontSize: 126, marginTop: 22 }}>nodus</div>
      <div style={{ fontSize: 38, marginTop: 30 }}>Your knowledge, interconnected.</div>
      <div style={{ color: '#b6b0a6', fontSize: 25, marginTop: 25 }}>Plain Markdown · WikiLinks · On your machine</div>
    </div>, size,
  )
}
