import { useEffect, useState } from 'react'
import { BrowserRouter, Routes, Route } from 'react-router-dom'
import HeroBar from './components/HeroBar'
import Overview from './pages/Overview'
import Board from './pages/Board'
import Settings from './pages/Settings'
import Workspace from './pages/Workspace'
import { isDemoMode, initDemo } from './api'

export default function App() {
  const [forceWide, setForceWide] = useState(false)
  const demo = isDemoMode()

  useEffect(() => {
    if (demo) initDemo().catch(() => {})
  }, [demo])

  return (
    <BrowserRouter>
      <div style={{ display: 'flex', flexDirection: 'column', height: '100%' }} className={forceWide ? 'force-wide' : ''}>
        {demo && <DemoBanner />}
        <HeroBar forceWide={forceWide} onToggleWide={() => setForceWide(!forceWide)} />
        <main style={{ flex: 1, display: 'flex', flexDirection: 'column', overflow: 'hidden', minHeight: 0 }}>
          <Routes>
            <Route path="/" element={<Overview />} />
            <Route path="/board" element={<Board />} />
            <Route path="/workspace" element={<Workspace />} />
            <Route path="/settings" element={<Settings />} />
          </Routes>
        </main>
      </div>
    </BrowserRouter>
  )
}

function DemoBanner() {
  return (
    <div style={{
      background: 'linear-gradient(90deg, #1f6feb 0%, #8250df 100%)',
      color: '#fff',
      textAlign: 'center',
      padding: '5px 16px',
      fontSize: 12,
      fontWeight: 600,
      letterSpacing: '0.3px',
    }}>
      DEMO MODE — All data is synthetic. Actions only affect the demo database.
    </div>
  )
}
