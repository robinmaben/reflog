import { useCallback, useEffect, useRef, useState } from 'react'
import { useNavigate, useLocation } from 'react-router-dom'
import { IconButton, Tooltip, Spinner } from '@primer/react'
import {
  SyncIcon,
  ScreenFullIcon,
  ScreenNormalIcon,
  GitBranchIcon,
  GearIcon,
} from '@primer/octicons-react'
import { fetchStats, triggerRefresh } from '../api'
import { timeAgo } from '../utils'

interface Props {
  forceWide: boolean
  onToggleWide: () => void
}

export default function HeroBar({ forceWide, onToggleWide }: Props) {
  const [stats, setStats] = useState<any>(null)
  const [refreshing, setRefreshing] = useState(false)
  const refreshingRef = useRef(false)
  const navigate = useNavigate()
  const location = useLocation()

  useEffect(() => { fetchStats().then(setStats) }, [])

  const doRefresh = useCallback(async () => {
    if (refreshingRef.current) return
    refreshingRef.current = true
    setRefreshing(true)
    try {
      await triggerRefresh()
      setStats(await fetchStats())
      window.dispatchEvent(new CustomEvent('reflog:refreshed'))
    } finally {
      refreshingRef.current = false
      setRefreshing(false)
    }
  }, [])

  useEffect(() => {
    const id = window.setInterval(() => { void doRefresh() }, 5 * 60 * 1000)
    return () => window.clearInterval(id)
  }, [doRefresh])

  const syncLabel = stats?.last_sync ? `Last refresh ${timeAgo(stats.last_sync)}` : ''
  const path = location.pathname
  const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window

  return (
    <div className="hero-bar">
      <span style={{ fontWeight: 700, fontSize: 15, cursor: 'pointer', letterSpacing: '-0.3px', display: 'inline-flex', alignItems: 'center', gap: 5 }} onClick={() => navigate('/')}>
        <GitBranchIcon size={16} fill="#656d76" /> reflog
      </span>

      {isTauri && (
        <div style={{ display: 'flex', gap: 4, marginLeft: 12 }}>
          <span className={`hero-nav-link ${path === '/' || path === '' ? 'active' : ''}`} onClick={() => navigate('/')}>Overview</span>
          <span className={`hero-nav-link ${path === '/board' ? 'active' : ''}`} onClick={() => navigate('/board')}>Tasks</span>
          <span className={`hero-nav-link ${path === '/workspace' ? 'active' : ''}`} onClick={() => navigate('/workspace')}>Workspace</span>
        </div>
      )}

      <div style={{ flex: 1 }} />

      {refreshing && (
        <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6, fontSize: 12, color: '#656d76' }}>
          <Spinner size="small" /> Refreshing...
        </span>
      )}

      {!refreshing && syncLabel && (
        <span style={{ fontSize: 11, color: '#8b949e', cursor: 'default' }} title={stats?.last_sync || ''}>{syncLabel}</span>
      )}

      <Tooltip text="Settings" direction="s">
        <IconButton icon={GearIcon} aria-label="Settings" variant="invisible" size="small" onClick={() => navigate('/settings')} />
      </Tooltip>
      <Tooltip text={forceWide ? 'Responsive' : 'Force wide'} direction="s">
        <IconButton icon={forceWide ? ScreenNormalIcon : ScreenFullIcon} aria-label="Toggle wide" variant="invisible" size="small" onClick={onToggleWide} />
      </Tooltip>
      <Tooltip text="Refresh all data" direction="s">
        <IconButton icon={SyncIcon} aria-label="Refresh" variant="invisible" size="small" onClick={doRefresh} disabled={refreshing}
          className={refreshing ? 'spin' : ''} />
      </Tooltip>
    </div>
  )
}
