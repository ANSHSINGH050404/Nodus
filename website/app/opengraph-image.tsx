import { ImageResponse } from 'next/og'

export const alt = 'Nodus. Write it down. Watch it connect. Local-first Markdown notes.'
export const size = { width: 1200, height: 630 }
export const contentType = 'image/png'

export default function Image() {
  return new ImageResponse(
    <div style={{ background: '#f7f7f0', color: '#1c2926', width: '100%', height: '100%', display: 'flex', flexDirection: 'column', justifyContent: 'center', padding: 90 }}>
      <div style={{ color: '#285d52', fontSize: 28, letterSpacing: 0 }}>Local notes. Connected thoughts.</div>
      <div style={{ fontSize: 126, marginTop: 22 }}>nodus</div>
      <div style={{ fontSize: 38, marginTop: 30 }}>Write it down. Watch it connect.</div>
      <div style={{ color: '#4f6259', fontSize: 25, marginTop: 25 }}>Plain Markdown · WikiLinks · On your machine</div>
    </div>, size,
  )
}
