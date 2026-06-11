import { useEffect, useRef, useState, type ReactNode } from 'react'
import { Spinner } from '@primer/react'
import {
  GitPullRequestIcon,
  GitBranchIcon,
  CopilotIcon,
  RocketIcon,
  CommentDiscussionIcon,
  LinkExternalIcon,
  HistoryIcon,
  CopyIcon,
  CheckIcon,
  SidebarExpandIcon,
  SidebarCollapseIcon,
} from '@primer/octicons-react'
import { fetchTimeline, fetchPullRequests, fetchBranches, fetchBuilds, fetchSessions, fetchSessionTranscript, fetchRepos, fetchStats, fetchBranchCommits, fetchPrThreads, fetchBuildForBranch, fetchBuildTimeline } from '../api'
import { timeAgo, groupByDay } from '../utils'

function durationStr(start: string | null, end: string | null): string {
  if (!start || !end) return ''
  try {
    const s = new Date(start).getTime()
    const e = new Date(end).getTime()
    if (isNaN(s) || isNaN(e)) return ''
    const sec = Math.floor((e - s) / 1000)
    if (sec < 60) return `${sec}s`
    return `${Math.floor(sec / 60)}m ${sec % 60}s`
  } catch { return '' }
}

type Tab = 'prs' | 'branches' | 'sessions' | 'builds' | 'log'
type PrFilter = 'active' | 'merged' | 'draft' | null
type LogFilter = 'mine' | 'team'
type TranscriptSegment =
  | { kind: 'text'; text: string }
  | { kind: 'datetime'; text: string }
  | { kind: 'reminder'; tag: string; title: string; text: string }

const STRUCTURED_TRANSCRIPT_TAG = /<(system_reminder|current_datetime)>\s*([\s\S]*?)\s*<\/\1>/g

function splitTranscriptContent(content: string): TranscriptSegment[] {
  const segments: TranscriptSegment[] = []
  let cursor = 0

  for (const match of content.matchAll(STRUCTURED_TRANSCRIPT_TAG)) {
    const index = match.index ?? 0
    const before = content.slice(cursor, index).trim()
    if (before) segments.push({ kind: 'text', text: before })

    if (match[1] === 'current_datetime') {
      segments.push({ kind: 'datetime', text: (match[2] ?? '').trim() })
    } else {
      segments.push(parseSystemReminder(match[2] ?? ''))
    }

    cursor = index + match[0].length
  }

  const after = content.slice(cursor).trim()
  if (after) segments.push({ kind: 'text', text: after })

  return segments.length > 0 ? segments : [{ kind: 'text', text: content }]
}

function parseSystemReminder(content: string): TranscriptSegment {
  const trimmed = content.trim()
  const child = /^<([a-z_]+)>\s*([\s\S]*?)\s*<\/\1>$/.exec(trimmed)
  const tag = child?.[1] ?? 'system_reminder'
  const text = (child?.[2] ?? trimmed).trim()
  const title = tag === 'sql_tables'
    ? 'SQL tables'
    : tag === 'todo_status'
      ? 'Todo status'
      : tag.replaceAll('_', ' ')

  return { kind: 'reminder', tag, title, text }
}

function formatTranscriptDate(value: string): string {
  const date = new Date(value)
  if (Number.isNaN(date.getTime())) return value
  return date.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
}

function reminderStatusClass(label: string): string {
  if (label === 'done') return 'done'
  if (label === 'blocked') return 'blocked'
  if (label === 'pending') return 'pending'
  return 'neutral'
}

function renderReminderBody(segment: Extract<TranscriptSegment, { kind: 'reminder' }>): ReactNode {
  if (segment.tag === 'sql_tables') {
    const tables = segment.text.replace(/^Available tables:\s*/i, '').split(',').map(t => t.trim()).filter(Boolean)
    return (
      <div className="transcript-reminder-pills">
        {tables.map(table => <span key={table} className="transcript-reminder-pill mono">{table}</span>)}
      </div>
    )
  }

  if (segment.tag === 'todo_status') {
    const lines = segment.text.split(/\r?\n/).map(line => line.trim()).filter(Boolean)
    const summary = lines[0] ?? ''
    const counts = [...summary.matchAll(/(\d+)\s+([a-z]+)/gi)].map(match => ({
      count: match[1],
      label: match[2].toLowerCase(),
    }))

    return (
      <>
        <div className="transcript-reminder-statuses">
          {counts.map(item => (
            <span key={item.label} className={`transcript-reminder-status ${reminderStatusClass(item.label)}`}>
              <span className="transcript-reminder-count">{item.count}</span> {item.label}
            </span>
          ))}
        </div>
        {lines.slice(1).map(line => <div key={line} className="transcript-reminder-note">{line}</div>)}
      </>
    )
  }

  return <div className="transcript-reminder-note">{segment.text}</div>
}

function renderTranscriptContent(content: string): ReactNode {
  const segments = splitTranscriptContent(content)
  if (segments.length === 1 && segments[0].kind === 'text') return segments[0].text

  return (
    <div className="transcript-content-stack">
      {segments.map((segment, index) => {
        if (segment.kind === 'text') {
          return <div key={index} className="transcript-text">{segment.text}</div>
        }

        if (segment.kind === 'datetime') {
          return (
            <div key={index} className="transcript-reminder-card transcript-reminder-card-context">
              <div className="transcript-reminder-header">
                <span>Session time</span>
                <span className="transcript-reminder-tag">context</span>
              </div>
              <div className="transcript-reminder-body">{formatTranscriptDate(segment.text)}</div>
            </div>
          )
        }

        return (
          <div key={index} className="transcript-reminder-card">
            <div className="transcript-reminder-header">
              <span>{segment.title}</span>
              <span className="transcript-reminder-tag">system</span>
            </div>
            <div className="transcript-reminder-body">{renderReminderBody(segment)}</div>
          </div>
        )
      })}
    </div>
  )
}

export default function Overview() {
  const [repos, setRepos] = useState<any[]>([])
  const [selectedRepo, setSelectedRepo] = useState<string | undefined>()
  const initialTab = (() => {
    const params = new URLSearchParams(window.location.search)
    const t = params.get('tab')
    if (t && ['prs', 'branches', 'sessions', 'builds', 'log'].includes(t)) return t as Tab
    return 'prs' as Tab
  })()
  const [tab, setTab] = useState<Tab>(initialTab)
  const [prFilter, setPrFilter] = useState<PrFilter>('active')
  const [authorFilter, setAuthorFilter] = useState<string | null>(null)
  const [logFilter, setLogFilter] = useState<LogFilter>('mine')
  const [timeline, setTimeline] = useState<any[]>([])
  const [prs, setPrs] = useState<any[]>([])
  const [branches, setBranches] = useState<any[]>([])
  const [builds, setBuilds] = useState<any[]>([])
  const [sessions, setSessions] = useState<any[]>([])
  const [loading, setLoading] = useState(true)
  const [selected, setSelected] = useState<any>(null)
  const [userId, setUserId] = useState<string>('')
  const [detailThreads, setDetailThreads] = useState<any[]>([])
  const [detailBuild, setDetailBuild] = useState<any>(null)
  const [detailCommits, setDetailCommits] = useState<any[]>([])
  const [detailTimeline, setDetailTimeline] = useState<any[]>([])
  const [detailTranscript, setDetailTranscript] = useState<any>(null)
  const [detailTranscriptLoading, setDetailTranscriptLoading] = useState(false)
  const [detailTranscriptError, setDetailTranscriptError] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const [detailWide, setDetailWide] = useState(false)
  const [refreshKey, setRefreshKey] = useState(0)
  const transcriptEndRef = useRef<HTMLDivElement | null>(null)

  // Fetch enriched detail data when selection changes
  useEffect(() => {
    setDetailThreads([]); setDetailBuild(null); setDetailCommits([]); setDetailTimeline([]); setCopied(false)
    setDetailTranscript(null); setDetailTranscriptLoading(false); setDetailTranscriptError(null)
    if (!selected) return
    let cancelled = false
    if (selected.session_id) {
      setDetailWide(true)
      setDetailTranscriptLoading(true)
      fetchSessionTranscript(selected.session_id).then(t => {
        if (!cancelled) setDetailTranscript(t)
      }).catch(e => {
        if (!cancelled) setDetailTranscriptError(e instanceof Error ? e.message : 'Transcript failed to load')
      }).finally(() => {
        if (!cancelled) setDetailTranscriptLoading(false)
      })
    }
    // PR: fetch threads + build for branch + commits
    if (selected.pr_id) {
      fetchPrThreads(selected.repo_id, selected.pr_id).then(t => setDetailThreads(Array.isArray(t) ? t : [])).catch(() => {})
      if (selected.source_branch) {
        fetchBuildForBranch(selected.source_branch).then(b => setDetailBuild(b || null)).catch(() => {})
      }
      if (selected.repo_id) {
        // Find the branch record to get its id for fetching commits
        const matchedBranch = branches.find((br: any) => br.branch_name === selected.source_branch && br.repo_id === selected.repo_id)
        if (matchedBranch) fetchBranchCommits(matchedBranch.id).then(c => setDetailCommits(Array.isArray(c) ? c : [])).catch(() => {})
      }
    }
    // Branch: fetch commits
    if (selected._type === 'branch' && selected.id) {
      fetchBranchCommits(selected.id).then(c => setDetailCommits(Array.isArray(c) ? c : [])).catch(() => {})
    }
    // Build: fetch timeline for failed builds
    if (selected._type === 'build' && selected.result === 'failed' && selected.build_id) {
      fetchBuildTimeline(selected.build_id, selected.repo_name).then(t => setDetailTimeline(Array.isArray(t) ? t : [])).catch(() => {})
    }
    return () => { cancelled = true }
  }, [selected])

  useEffect(() => {
    fetchRepos().then(setRepos)
    fetchStats().then(s => setUserId(s.user_id || ''))
  }, [refreshKey])

  useEffect(() => {
    setLoading(true)
    Promise.all([
      fetchTimeline(selectedRepo, logFilter === 'team' ? 'team' : 'mine'),
      fetchPullRequests(selectedRepo),
      fetchBranches(selectedRepo),
      fetchBuilds(selectedRepo),
      fetchSessions(selectedRepo),
    ]).then(([tl, pr, br, bu, se]) => {
      setTimeline(tl); setPrs(pr); setBranches(br); setBuilds(bu); setSessions(se); setLoading(false)
    })
  }, [selectedRepo, logFilter, refreshKey])

  useEffect(() => {
    const handleRefresh = () => setRefreshKey(key => key + 1)
    window.addEventListener('reflog:refreshed', handleRefresh)
    return () => window.removeEventListener('reflog:refreshed', handleRefresh)
  }, [])

  useEffect(() => {
    if (!detailTranscriptLoading && detailTranscript?.messages?.length) {
      window.requestAnimationFrame(() => transcriptEndRef.current?.scrollIntoView({ block: 'end' }))
    }
  }, [detailTranscript, detailTranscriptLoading])

  // Close detail panel on Esc
  useEffect(() => {
    const handleKey = (e: KeyboardEvent) => { if (e.key === 'Escape') setSelected(null) }
    document.addEventListener('keydown', handleKey)
    return () => { document.removeEventListener('keydown', handleKey) }
  }, [])

  const tabCounts: Record<Tab, number> = { prs: prs.length, branches: branches.length, sessions: sessions.length, builds: builds.length, log: timeline.length }
  const tabIcons: Record<Tab, any> = { prs: GitPullRequestIcon, branches: GitBranchIcon, sessions: CopilotIcon, builds: RocketIcon, log: HistoryIcon }
  const tabLabels: Record<Tab, string> = { prs: 'PRs', branches: 'Branches', sessions: 'Sessions', builds: 'Builds', log: 'Activity Log' }

  const copyBranch = (name: string) => {
    navigator.clipboard.writeText(name).then(() => { setCopied(true); setTimeout(() => setCopied(false), 1500) })
  }
  const detailTitle = selected ? (selected.summary || selected.title || selected.description || selected.branch_name || selected.pipeline_name || selected.session_id) : ''
  const transcriptRoleLabel = (role: string) => role === 'user' ? 'You' : 'Copilot'

  return (
    <div style={{ height: 'calc(100vh - 41px)', display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      {/* Repo filter — full width, top level */}
      <div style={{ display: 'flex', gap: 4, padding: '10px 16px', borderBottom: '1px solid #d1d9e0', flexWrap: 'wrap', flexShrink: 0 }}>
        <span className={`filter-pill ${!selectedRepo ? 'active' : ''}`} onClick={() => setSelectedRepo(undefined)}>All</span>
        {repos.map((r: any) => (
          <span key={r.name} className={`filter-pill ${selectedRepo === r.name ? 'active' : ''}`}
            onClick={() => setSelectedRepo(selectedRepo === r.name ? undefined : r.name)}>{r.name}</span>
        ))}
      </div>

      {/* Tab bar — below repo filter */}
      <div style={{ padding: '0 16px', flexShrink: 0 }}>
        <div className="tab-bar">
          {(['prs', 'branches', 'sessions', 'builds', 'log'] as Tab[]).map(t => {
            const Icon = tabIcons[t]
            return (
              <span key={t} className={`tab-item ${tab === t ? 'active' : ''}`} onClick={() => setTab(t)}>
                {Icon && <Icon size={14} />} {tabLabels[t]} <span className="tab-counter">{tabCounts[t]}</span>
              </span>
            )
          })}
        </div>
      </div>

      {/* Content area — split: main + detail panel */}
      <div style={{ display: 'flex', flex: 1, overflow: 'hidden' }}>
      <div style={{ flex: 1, overflow: 'auto', padding: 16, position: 'relative' }}>
        {loading ? <Spinner size="medium" /> : (
          <>
            {/* ═══ PRs ═══ */}
            {tab === 'prs' && prs.length > 0 && (() => {
              const filterPr = (p: any) => {
                if (prFilter === null) return true
                if (prFilter === 'active') return p.status === 'active' && !p.is_draft
                if (prFilter === 'merged') return p.status === 'completed'
                if (prFilter === 'draft') return p.is_draft
                return true
              }
              const myPrs = prs.filter((p: any) => p.author_id === userId && filterPr(p))
              const assignedToMe = prs.filter((p: any) => p.author_id !== userId && p.status === 'active' && (p.vote_status === null || p.vote_status === 0) && filterPr(p))
              const teamPrs = prs.filter((p: any) => p.author_id !== userId && !(p.status === 'active' && (p.vote_status === null || p.vote_status === 0)) && filterPr(p))

              const voteLabel = (v: number) => v === 10 ? 'Approved' : v === 5 ? 'Approved w/ suggestions' : v === -5 ? 'Waiting' : v === -10 ? 'Rejected' : ''
              const voteBadge = (v: number) => v === 10 ? 'badge-success' : v === 5 ? 'badge-success' : v === -5 ? 'badge-warning' : v === -10 ? 'badge-danger' : 'badge-muted'

              const parseReviewers = (raw: string | null) => {
                if (!raw) return []
                try {
                  const parsed = JSON.parse(raw)
                  return Array.isArray(parsed) ? parsed : [parsed]
                } catch { return [] }
              }

              const renderPrTable = (items: any[], showReviewers: boolean) => (
                <table className="data-table" style={{ tableLayout: 'fixed', width: '100%' }}>
                  <thead>
                    <tr>
                      <th style={{ width: '12%' }}>Repo</th>
                      <th style={{ width: '40%' }}>PR</th>
                      <th style={{ width: '6%', textAlign: 'right' }}>Threads</th>
                      <th style={{ width: '20%' }}>Reviewers</th>
                      <th style={{ width: '11%', textAlign: 'right' }}>Last pushed</th>
                      <th style={{ width: '11%', textAlign: 'right' }}>Created at</th>
                    </tr>
                  </thead>
                  <tbody>
                    {items.map((p: any) => (
                      <tr key={p.pr_id} onClick={() => setSelected(p)} style={{ cursor: 'pointer' }}>
                        <td className="muted-sm">{p.repo_name}</td>
                        <td>
                          <span style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                            <GitPullRequestIcon size={14} fill={p.status === 'completed' ? '#8250df' : p.is_draft ? '#8b949e' : '#1a7f37'} />
                            <a href={p.url} target="_blank" rel="noreferrer" onClick={e => e.stopPropagation()}>
                              #{p.pr_id}: {p.title}
                            </a>
                          </span>
                        </td>
                        <td style={{ textAlign: 'right' }}>{p.thread_count_active > 0 && <span className="hero-stat"><CommentDiscussionIcon size={12} /> {p.thread_count_active}</span>}</td>
                        <td>
                          {showReviewers && (
                            <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap' }}>
                              {parseReviewers(p.reviewers).filter((rv: any) => !rv.name.startsWith('[TEAM')).map((rv: any, ri: number) => (
                                <span key={ri} className={`badge ${voteBadge(rv.vote)}`}>
                                  {rv.name.split(' ')[0]}{voteLabel(rv.vote) ? ` · ${voteLabel(rv.vote)}` : ''}
                                </span>
                              ))}
                            </div>
                          )}
                        </td>
                        <td style={{ textAlign: 'right' }} className="muted-sm">{timeAgo(p.last_pushed)}</td>
                        <td style={{ textAlign: 'right' }} className="muted-sm">{timeAgo(p.created_date)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              )

              return (
                <div>
                  {/* PR filter pills */}
                  <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 12 }}>
                    <GitPullRequestIcon size={14} />
                    <span style={{ fontSize: 13, fontWeight: 600, color: '#656d76' }}>Pull Requests</span>
                    <div style={{ display: 'flex', gap: 4, marginLeft: 8 }}>
                      {(['active', 'merged', 'draft'] as const).map(f => (
                        <span key={f} className={`filter-pill ${prFilter === f ? 'active' : ''}`} onClick={() => setPrFilter(prFilter === f ? null : f)}>
                          {f.charAt(0).toUpperCase() + f.slice(1)}
                        </span>
                      ))}
                    </div>
                  </div>

                  {myPrs.length > 0 && (
                    <div style={{ marginBottom: 16 }}>
                      <div style={{ fontSize: 12, fontWeight: 600, color: '#8b949e', marginBottom: 6, textTransform: 'uppercase', letterSpacing: 0.5 }}>My PRs ({myPrs.length})</div>
                      {renderPrTable(myPrs, false)}
                    </div>
                  )}

                  {assignedToMe.length > 0 && (
                    <div style={{ marginBottom: 16 }}>
                      <div style={{ fontSize: 12, fontWeight: 600, color: '#cf222e', marginBottom: 6, textTransform: 'uppercase', letterSpacing: 0.5 }}>Assigned to me ({assignedToMe.length})</div>
                      {renderPrTable(assignedToMe, true)}
                    </div>
                  )}

                  {teamPrs.length > 0 && (() => {
                    const authors = [...new Set(teamPrs.map((p: any) => p.author))].sort()
                    const filteredTeam = authorFilter ? teamPrs.filter((p: any) => p.author === authorFilter) : teamPrs
                    return (
                      <div>
                        <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 6 }}>
                          <span style={{ fontSize: 12, fontWeight: 600, color: '#8b949e', textTransform: 'uppercase', letterSpacing: 0.5 }}>Team PRs ({filteredTeam.length})</span>
                          <div style={{ display: 'flex', gap: 3, flexWrap: 'wrap' }}>
                            {authors.map(a => (
                              <span key={a} className={`filter-pill ${authorFilter === a ? 'active' : ''}`}
                                style={{ fontSize: 11, padding: '1px 8px' }}
                                onClick={() => setAuthorFilter(authorFilter === a ? null : a)}>
                                {a.split(' ')[0]}
                              </span>
                            ))}
                          </div>
                        </div>
                        {renderPrTable(filteredTeam, true)}
                      </div>
                    )
                  })()}

                  {myPrs.length === 0 && assignedToMe.length === 0 && teamPrs.length === 0 && (
                    <div className="muted-sm" style={{ padding: 12 }}>No {prFilter} PRs found.</div>
                  )}
                </div>
              )
            })()}

            {/* ═══ Sessions ═══ */}
            {tab === 'sessions' && sessions.length > 0 && (
              <div>
                {sessions.map((s: any, i: number) => (
                  <div key={i} className="session-card" onClick={() => setSelected(s)} style={{ cursor: 'pointer' }}>
                    <div className="session-card-header">
                      <div>
                        <div className="session-card-title"><CopilotIcon size={14} /> {s.summary || s.branch || s.worktree_name || s.session_id}</div>
                        <div className="session-card-meta">{[s.repo_name, s.branch, s.worktree_name].filter(Boolean).join(' · ') || s.path}</div>
                        <div className="session-card-meta">Last active: {timeAgo(s.last_modified)}</div>
                      </div>
                      <span className={`badge ${s.status === 'active' ? 'badge-success' : s.status === 'stale' ? 'badge-warning' : 'badge-muted'}`}>{s.status}</span>
                    </div>
                  </div>
                ))}
              </div>
            )}

            {/* ═══ Builds ═══ */}
            {tab === 'builds' && builds.length > 0 && (
              <div>
                <table className="data-table">
                  <thead><tr><th>Repo</th><th>Pipeline</th><th>Build #</th><th>Result</th><th>Branch</th><th>Started by</th><th>Duration</th><th style={{ textAlign: 'right' }}>When</th></tr></thead>
                  <tbody>
                    {builds.map((b: any, i: number) => (
                      <tr key={i} onClick={() => setSelected({ ...b, _type: 'build' })} style={{ cursor: 'pointer' }}>
                        <td className="muted-sm">{b.repo_name}</td>
                        <td>{b.pipeline_name}</td>
                        <td className="muted-sm">{b.build_number || ''}</td>
                        <td><span className={`badge ${b.result === 'succeeded' ? 'badge-success' : b.result === 'failed' ? 'badge-danger' : 'badge-muted'}`}>{b.result || b.status}</span></td>
                        <td className="mono">{b.source_branch}</td>
                        <td className="muted-sm">{b.requested_by || ''}</td>
                        <td className="muted-sm">{durationStr(b.start_time, b.finish_time)}</td>
                        <td style={{ textAlign: 'right' }} className="muted-sm">{timeAgo(b.start_time)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}

            {/* ═══ Branches ═══ */}
            {tab === 'branches' && branches.length > 0 && (
              <div>
                <table className="data-table">
                  <thead><tr><th>Repo</th><th>Branch</th><th>Last Commit</th><th style={{ textAlign: 'right' }}>Age</th></tr></thead>
                  <tbody>
                    {branches.map((b: any, i: number) => (
                      <tr key={i} onClick={() => setSelected({ ...b, _type: 'branch' })} style={{ cursor: 'pointer' }}>
                        <td className="muted-sm">{b.repo_name}</td>
                        <td>
                          <span className="mono">{b.branch_name}</span>
                          {b.is_worktree ? <span className="badge badge-info" style={{ marginLeft: 4 }}>worktree</span> : null}
                        </td>
                        <td>{b.last_commit_msg}</td>
                        <td style={{ textAlign: 'right' }} className="muted-sm">{timeAgo(b.last_commit_date)}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            )}

            {/* ═══ Activity Log ═══ */}
            {tab === 'log' && (
              <div>
                {/* My Activity / Team Activity filter */}
                <div style={{ display: 'flex', alignItems: 'center', gap: 8, marginBottom: 16 }}>
                  <HistoryIcon size={14} fill="#656d76" />
                  <span style={{ fontSize: 13, fontWeight: 600, color: '#656d76' }}>Activity Log</span>
                  <div style={{ display: 'flex', gap: 4, marginLeft: 8 }}>
                    <span className={`filter-pill ${logFilter === 'mine' ? 'active' : ''}`} onClick={() => setLogFilter('mine')}>My Activity</span>
                    <span className={`filter-pill ${logFilter === 'team' ? 'active' : ''}`} onClick={() => setLogFilter('team')}>Team Activity</span>
                  </div>
                </div>

                {(() => {
                  const dayGroups = groupByDay(timeline)
                  return Array.from(dayGroups.entries()).map(([day, evts]) => (
                    <div key={day} style={{ marginBottom: 24 }}>
                      <div className="timeline-day-header"><span className="timeline-day-label">{day}</span></div>
                      <div className="timeline-track">
                        {evts.map((e: any, i: number) => {
                          const nodeClass =
                            e.type === 'pr' && e.icon === 'merged' ? 'merged' :
                            e.type === 'pr' && e.icon === 'open' ? 'open' :
                            e.type === 'pr' && e.icon === 'draft' ? 'draft' :
                            e.type === 'build' ? 'failed' : 'session'
                          return (
                            <div key={i} className={`timeline-entry ${selected === e ? 'selected' : ''}`} onClick={() => setSelected(e)}>
                              <div className={`timeline-node ${nodeClass}`} />
                              <span className="timeline-age">{timeAgo(e.timestamp)}</span>
                              <div style={{ flex: 1, minWidth: 0 }}>
                                <div className="timeline-title">
                                  {logFilter === 'team' && e.author && <span className="muted-sm" style={{ marginRight: 4 }}>{e.author.split(' ')[0]}:</span>}
                                  {e.pr_id ? `#${e.pr_id} — ` : ''}{e.title}
                                </div>
                                {e.description && <div className="timeline-desc">{e.description.substring(0, 200)}{e.description.length > 200 ? '...' : ''}</div>}
                                <div className="timeline-meta">{e.repo}{e.branch ? ` · ${e.branch}` : ''}</div>
                              </div>
                            </div>
                          )
                        })}
                      </div>
                    </div>
                  ))
                })()}
              </div>
            )}
          </>
        )}

        {/* ═══ Detail panel (persistent right side) ═══ */}
      </div>

      {selected && (
        <div className="pane-detail" style={detailWide ? { width: '50%', minWidth: 520 } : undefined}>
          {/* ── Header: icon + title + expand + close ── */}
          <div style={{ display: 'flex', alignItems: 'center', gap: 6, marginBottom: 12 }}>
            {selected.pr_id && <GitPullRequestIcon size={16} fill={selected.status === 'completed' || selected.icon === 'merged' ? '#8250df' : selected.is_draft ? '#8b949e' : '#1a7f37'} />}
            {selected._type === 'build' && <RocketIcon size={16} />}
            {selected._type === 'branch' && <GitBranchIcon size={16} fill="#0969da" />}
            {selected.type === 'build' && !selected._type && <RocketIcon size={16} />}
            <span className="detail-heading" style={{ flex: 1 }}>{detailTitle}</span>
            <span onClick={() => setDetailWide(!detailWide)} style={{ cursor: 'pointer', padding: '2px 6px', borderRadius: 4, border: '1px solid #d1d9e0', fontSize: 11, color: '#8b949e' }} title={detailWide ? 'Collapse' : 'Expand'}>
              {detailWide ? <SidebarCollapseIcon size={12} /> : <SidebarExpandIcon size={12} />}
            </span>
            <span onClick={() => setSelected(null)} style={{ cursor: 'pointer', padding: '2px 6px', borderRadius: 4, border: '1px solid #d1d9e0', fontSize: 11, color: '#8b949e' }}>✕</span>
          </div>

          {/* ── Repo + entity ID line ── */}
          {(selected.pr_id || selected.repo_name) && (
            <div className="muted-sm" style={{ marginBottom: 8 }}>
              {selected.repo_name || selected.repo}{selected.pr_id ? ` · #${selected.pr_id}` : ''}
              {selected.build_number && selected._type === 'build' ? ` · ${selected.build_number}` : ''}
              {selected.url && <a href={selected.url} target="_blank" rel="noreferrer" style={{ marginLeft: 6 }}><LinkExternalIcon size={12} /></a>}
            </div>
          )}

          {selected.session_id && (
            <>
              <div className="detail-section">
                <div className="detail-label">Session</div>
                <div className="mono" style={{ fontSize: 12 }}>{selected.session_id}</div>
                {selected.path && <div className="muted-sm" style={{ marginTop: 4 }}>{selected.path}</div>}
              </div>

              <div className="detail-section">
                <div className="detail-label">
                  Transcript
                  {detailTranscript && (
                    <span className="muted-sm" style={{ marginLeft: 6, textTransform: 'none', letterSpacing: 0 }}>
                      {detailTranscript.returned_count} of {detailTranscript.message_count} messages
                    </span>
                  )}
                </div>
                {detailTranscriptLoading ? (
                  <div className="transcript-loading"><Spinner size="small" /> Loading transcript...</div>
                ) : detailTranscriptError ? (
                  <div className="muted-sm">{detailTranscriptError}</div>
                ) : detailTranscript?.messages?.length ? (
                  <div className="session-transcript">
                    {detailTranscript.truncated && <div className="muted-sm">Showing latest {detailTranscript.returned_count} saved messages.</div>}
                    {detailTranscript.messages.map((m: any, i: number) => (
                      <div key={`${m.timestamp || i}-${i}`} className={`transcript-message ${m.role}`}>
                        <div className="transcript-message-meta">
                          <span className={`transcript-author ${m.role}`}>
                            {m.role === 'assistant' && <CopilotIcon size={12} />}
                            {transcriptRoleLabel(m.role)}
                          </span>
                          {m.timestamp && <span>{timeAgo(m.timestamp)}</span>}
                        </div>
                        <div className="transcript-message-body">{renderTranscriptContent(m.content || '')}</div>
                      </div>
                    ))}
                    <div ref={transcriptEndRef} />
                  </div>
                ) : (
                  <div className="muted-sm">No saved transcript messages found.</div>
                )}
              </div>
            </>
          )}

          {/* ══════════ PR DETAIL ══════════ */}
          {selected.pr_id && (
            <>
              {selected.description && (
                <div className="detail-section">
                  <div className="detail-label">Why</div>
                  <div style={{ fontSize: 12, color: '#656d76', lineHeight: 1.5 }}>{selected.description}</div>
                </div>
              )}

              {(selected.branch || selected.source_branch) && (
                <div className="detail-section">
                  <div className="detail-label">Branch</div>
                  <div>
                    <span className="detail-branch">{selected.branch || selected.source_branch}</span>
                    <button className="detail-copy-btn" onClick={() => copyBranch(selected.branch || selected.source_branch)}>
                      {copied ? <><CheckIcon size={12} /> Copied</> : <><CopyIcon size={12} /> Copy</>}
                    </button>
                  </div>
                </div>
              )}

              {/* Build status for this PR's branch */}
              {detailBuild && (
                <div className="detail-section">
                  <div className="detail-label">Build</div>
                  <div className="detail-build-badge">
                    <span className={`badge ${detailBuild.result === 'succeeded' ? 'badge-success' : detailBuild.result === 'failed' ? 'badge-danger' : 'badge-muted'}`}>
                      {detailBuild.result || detailBuild.status}
                    </span>
                    <span className="muted-sm">{detailBuild.pipeline_name}</span>
                    <span className="muted-sm">{durationStr(detailBuild.start_time, detailBuild.finish_time)}</span>
                  </div>
                </div>
              )}

              {/* Thread previews */}
              {(selected.thread_count_active > 0 || detailThreads.length > 0) && (
                <div className="detail-section">
                  <div className="detail-label">
                    Threads
                    <span className="muted-sm" style={{ marginLeft: 6, textTransform: 'none', letterSpacing: 0 }}>
                      {selected.thread_count_active || 0} active · {selected.thread_count_resolved || 0} resolved
                    </span>
                  </div>
                  {detailThreads.length > 0 ? (
                    <div style={{ marginTop: 4 }}>
                      {detailThreads.map((t: any, i: number) => (
                        <div key={i} className={`detail-thread ${t.status === 'active' ? 'active' : 'resolved'}`}>
                          <div className="detail-thread-author">{t.author}</div>
                          <div className="detail-thread-body">{(t.content || '').substring(0, 120)}{(t.content || '').length > 120 ? '...' : ''}</div>
                        </div>
                      ))}
                    </div>
                  ) : (
                    <div style={{ fontSize: 13, marginTop: 4 }}><CommentDiscussionIcon size={14} /> {selected.thread_count_active} active · {selected.thread_count_resolved || 0} resolved</div>
                  )}
                </div>
              )}

              {/* Vote */}
              {selected.vote_status !== undefined && selected.vote_status !== null && selected.vote_status !== 0 && (
                <div className="detail-section">
                  <div className="detail-label">Vote</div>
                  <div style={{ fontSize: 13 }}>
                    {selected.vote_status === 10 ? 'Approved' : selected.vote_status === 5 ? 'Approved w/ suggestions' : selected.vote_status === -5 ? 'Waiting for author' : 'Rejected'}
                  </div>
                </div>
              )}

              {/* Reviewers */}
              {selected.reviewers && (() => {
                try {
                  const revs = JSON.parse(selected.reviewers)
                  const list = Array.isArray(revs) ? revs : [revs]
                  const people = list.filter((rv: any) => !rv.name.startsWith('[TEAM'))
                  if (people.length === 0) return null
                  return (
                    <div className="detail-section">
                      <div className="detail-label">Reviewers</div>
                      <div style={{ display: 'flex', flexDirection: 'column', gap: 4 }}>
                        {people.map((rv: any, i: number) => (
                          <div key={i} style={{ display: 'flex', alignItems: 'center', gap: 6, fontSize: 13 }}>
                            <span className={`badge ${rv.vote === 10 ? 'badge-success' : rv.vote === 5 ? 'badge-success' : rv.vote < 0 ? 'badge-danger' : 'badge-muted'}`}>
                              {rv.name}{rv.vote === 10 ? ' · Approved' : rv.vote === 5 ? ' · Approved w/ suggestions' : rv.vote === -5 ? ' · Waiting' : rv.vote === -10 ? ' · Rejected' : ''}
                            </span>
                          </div>
                        ))}
                      </div>
                    </div>
                  )
                } catch { return null }
              })()}

              {/* Commits for this PR's branch */}
              {detailCommits.length > 0 && (
                <div className="detail-section">
                  <div className="detail-label">Commits</div>
                  <div className="detail-commit-tml">
                    {detailCommits.map((c: any, i: number) => (
                      <div key={i} className="detail-commit">
                        <span className="detail-commit-hash">{c.short_hash || (c.hash || '').substring(0, 7)}</span>
                        <span className="detail-commit-msg">{c.message}</span>
                        <div className="detail-commit-meta">{c.author} · {timeAgo(c.commit_date)}</div>
                      </div>
                    ))}
                  </div>
                </div>
              )}
            </>
          )}

          {/* ══════════ BRANCH DETAIL ══════════ */}
          {selected._type === 'branch' && !selected.pr_id && (
            <>
              <div className="detail-section">
                <div className="detail-label">Branch</div>
                <div>
                  <span className="detail-branch">{selected.branch_name}</span>
                  {selected.is_worktree ? <span className="badge badge-info" style={{ marginLeft: 6 }}>worktree</span> : null}
                  <button className="detail-copy-btn" onClick={() => copyBranch(selected.branch_name)}>
                    {copied ? <><CheckIcon size={12} /> Copied</> : <><CopyIcon size={12} /> Copy</>}
                  </button>
                </div>
              </div>

              {/* Linked PR */}
              {(() => {
                const linkedPr = prs.find((p: any) => p.source_branch === selected.branch_name)
                if (!linkedPr) return null
                return (
                  <div className="detail-section">
                    <div className="detail-label">Linked PR</div>
                    <div style={{ fontSize: 13, display: 'flex', alignItems: 'center', gap: 6 }}>
                      <GitPullRequestIcon size={14} fill={linkedPr.status === 'completed' ? '#8250df' : '#1a7f37'} />
                      <a href={linkedPr.url} target="_blank" rel="noreferrer">#{linkedPr.pr_id}: {linkedPr.title}</a>
                      {linkedPr.thread_count_active > 0 && <span className="badge badge-warning">{linkedPr.thread_count_active} threads</span>}
                    </div>
                  </div>
                )
              })()}

              {/* Commit timeline */}
              {detailCommits.length > 0 && (
                <div className="detail-section">
                  <div className="detail-label">Commits</div>
                  <div className="detail-commit-tml">
                    {detailCommits.map((c: any, i: number) => (
                      <div key={i} className="detail-commit">
                        <span className="detail-commit-hash">{c.short_hash || (c.hash || '').substring(0, 7)}</span>
                        <span className="detail-commit-msg">{c.message}</span>
                        <div className="detail-commit-meta">{c.author} · {timeAgo(c.commit_date)}</div>
                      </div>
                    ))}
                  </div>
                </div>
              )}

              {/* Last commit fallback */}
              {detailCommits.length === 0 && selected.last_commit_msg && (
                <div className="detail-section">
                  <div className="detail-label">Last Commit</div>
                  <div style={{ fontSize: 12 }}>
                    <span className="detail-commit-hash">{selected.last_commit_hash}</span>
                    <span className="detail-commit-msg">{selected.last_commit_msg}</span>
                    <div className="detail-commit-meta">{timeAgo(selected.last_commit_date)}</div>
                  </div>
                </div>
              )}
            </>
          )}

          {/* ══════════ BUILD DETAIL ══════════ */}
          {selected._type === 'build' && !selected.pr_id && (
            <>
              <div className="detail-section">
                <span className={`badge ${selected.result === 'succeeded' ? 'badge-success' : selected.result === 'failed' ? 'badge-danger' : selected.result === 'canceled' ? 'badge-muted' : 'badge-info'}`}>
                  {selected.result || selected.status}
                </span>
              </div>

              <div className="detail-section">
                <div className="detail-label">Pipeline</div>
                <div style={{ fontSize: 13 }}>{selected.pipeline_name}</div>
              </div>

              {selected.source_branch && (
                <div className="detail-section">
                  <div className="detail-label">Branch</div>
                  <div>
                    <span className="detail-branch">{selected.source_branch}</span>
                    <button className="detail-copy-btn" onClick={() => copyBranch(selected.source_branch)}>
                      {copied ? <><CheckIcon size={12} /> Copied</> : <><CopyIcon size={12} /> Copy</>}
                    </button>
                  </div>
                </div>
              )}

              {selected.requested_by && (
                <div className="detail-section">
                  <div className="detail-label">Started by</div>
                  <div style={{ fontSize: 13 }}>{selected.requested_by}</div>
                </div>
              )}

              <div className="detail-section">
                <div className="detail-label">Duration</div>
                <div style={{ fontSize: 13 }}>{durationStr(selected.start_time, selected.finish_time) || '—'}</div>
              </div>

              <div className="detail-section">
                <div className="detail-label">When</div>
                <div style={{ fontSize: 13 }}>{timeAgo(selected.start_time)}</div>
              </div>

              {/* Failed steps */}
              {selected.result === 'failed' && detailTimeline.length > 0 && (
                <div className="detail-section">
                  <div className="detail-label">Failed Steps</div>
                  {detailTimeline.filter((s: any) => s.result === 'failed').map((s: any, i: number) => (
                    <div key={i} className="detail-step-failed">
                      <div className="detail-step-name">{s.name}</div>
                      {s.issues && s.issues.length > 0 && (
                        <div className="detail-step-error">{s.issues.map((iss: any) => iss.message).join('\n')}</div>
                      )}
                    </div>
                  ))}
                </div>
              )}

              {selected.url && (
                <div className="detail-section">
                  <a href={selected.url} target="_blank" rel="noreferrer" style={{ fontSize: 12, display: 'inline-flex', alignItems: 'center', gap: 4 }}>
                    <LinkExternalIcon size={12} /> Open in ADO
                  </a>
                </div>
              )}
            </>
          )}

          {/* ══════════ TIMELINE/SESSION DETAIL (legacy) ══════════ */}
          {!selected.pr_id && !selected._type && selected.description && (
            <div className="detail-section">
              <div className="detail-label">Description</div>
              <div style={{ fontSize: 12, color: '#656d76', lineHeight: 1.5 }}>{selected.description}</div>
            </div>
          )}
          {!selected.pr_id && !selected._type && (selected.branch || selected.source_branch) && (
            <div className="detail-section">
              <div className="detail-label">Branch</div>
              <div><span className="detail-branch">{selected.branch || selected.source_branch}</span></div>
            </div>
          )}
        </div>
      )}
      </div>
    </div>
  )
}
