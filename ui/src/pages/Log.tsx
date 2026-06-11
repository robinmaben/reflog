import { useEffect, useMemo, useState } from 'react'
import { Spinner } from '@primer/react'
import {
  GitBranchIcon,
} from '@primer/octicons-react'
import { fetchTimeline, fetchRepos } from '../api'
import { timeAgo, groupByDay } from '../utils'

export default function Log() {
  const [repos, setRepos] = useState<any[]>([])
  const [selectedRepo, setSelectedRepo] = useState<string | undefined>()
  const [timeline, setTimeline] = useState<any[]>([])
  const [loading, setLoading] = useState(true)

  useEffect(() => { fetchRepos().then(setRepos) }, [])

  useEffect(() => {
    setLoading(true)
    fetchTimeline(selectedRepo).then(tl => { setTimeline(tl); setLoading(false) })
  }, [selectedRepo])

  const dayGroups = useMemo(() => groupByDay(timeline), [timeline])

  return (
    <div style={{ maxWidth: 700, margin: '0 auto', padding: 24 }}>
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
        <GitBranchIcon size={16} fill="#656d76" />
        <span style={{ fontSize: 16, fontWeight: 600 }}>Reflog</span>
      </div>

      {/* Repo filter */}
      <div style={{ display: 'flex', gap: 4, marginBottom: 20, flexWrap: 'wrap' }}>
        <span className={`filter-pill ${!selectedRepo ? 'active' : ''}`} onClick={() => setSelectedRepo(undefined)}>All</span>
        {repos.map((r: any) => (
          <span key={r.name} className={`filter-pill ${selectedRepo === r.name ? 'active' : ''}`}
            onClick={() => setSelectedRepo(selectedRepo === r.name ? undefined : r.name)}>{r.name}</span>
        ))}
      </div>

      {loading ? <Spinner size="medium" /> : (
        Array.from(dayGroups.entries()).map(([day, events]) => (
          <div key={day} style={{ marginBottom: 24 }}>
            <div className="timeline-day-header"><span className="timeline-day-label">{day}</span></div>
            <div className="timeline-track">
              {events.map((e: any, i: number) => {
                const nodeClass =
                  e.type === 'pr' && e.icon === 'merged' ? 'merged' :
                  e.type === 'pr' && e.icon === 'open' ? 'open' :
                  e.type === 'pr' && e.icon === 'draft' ? 'draft' :
                  e.type === 'build' ? 'failed' : 'session'
                return (
                  <div key={i} className="timeline-entry">
                    <div className={`timeline-node ${nodeClass}`} />
                    <span className="timeline-age">{timeAgo(e.timestamp)}</span>
                    <div style={{ flex: 1, minWidth: 0 }}>
                      <div className="timeline-title">
                        {e.pr_id ? `#${e.pr_id} — ` : ''}{e.title}
                      </div>
                      {e.description && (
                        <div className="timeline-desc">
                          {e.description.substring(0, 200)}{e.description.length > 200 ? '...' : ''}
                        </div>
                      )}
                      <div className="timeline-meta">{e.repo}{e.branch ? ` · ${e.branch}` : ''}</div>
                    </div>
                  </div>
                )
              })}
            </div>
          </div>
        ))
      )}
    </div>
  )
}
