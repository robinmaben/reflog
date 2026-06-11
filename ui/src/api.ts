/**
 * API abstraction layer — dual-mode: Tauri invoke (desktop) or fetch (web).
 *
 * When running inside Tauri, all calls go through IPC invoke().
 * When running as a standalone web app, calls go to the FastAPI backend.
 */

const API = 'http://localhost:8000';

// Detect Tauri environment
const isTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Fetch wrapper that throws on non-2xx responses */
async function fetchOk(url: string, init?: RequestInit): Promise<Response> {
  const res = await fetch(url, init);
  if (!res.ok) {
    const body = await res.text().catch(() => '');
    throw new Error(`HTTP ${res.status}: ${body || res.statusText}`);
  }
  return res;
}

// Lazy-loaded invoke function (only imported in Tauri context)
let _invoke: ((cmd: string, args?: Record<string, unknown>) => Promise<unknown>) | null = null;

async function invoke<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (!_invoke) {
    const tauri = await import('@tauri-apps/api/core');
    _invoke = tauri.invoke;
  }
  return _invoke(cmd, args) as Promise<T>;
}

/** Check if we're in demo mode via URL param */
export function isDemoMode(): boolean {
  return new URLSearchParams(window.location.search).has('demo');
}

function demoParam(): string {
  return isDemoMode() ? 'demo=true' : '';
}

function qs(...parts: string[]): string {
  const all = parts.filter(Boolean);
  return all.length ? '?' + all.join('&') : '';
}

// ─── Status & Setup ───

export async function initDemo(): Promise<{ ok: boolean }> {
  if (isTauri) {
    return invoke('init_demo', { demo: true });
  }
  const res = await fetchOk(`${API}/api/demo/init`, { method: 'POST' });
  return res.json();
}

export async function fetchStatus() {
  if (isTauri) {
    return invoke('get_status', { demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/status${qs(demoParam())}`);
  return res.json();
}

export async function setupConfig(data: Record<string, string>) {
  if (isTauri) {
    return invoke('setup_config', { data });
  }
  const res = await fetchOk(`${API}/api/setup`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(data),
  });
  return res.json();
}

// ─── Stats & Refresh ───

export async function fetchStats() {
  if (isTauri) {
    return invoke('get_stats', { demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/stats${qs(demoParam())}`);
  return res.json();
}

export async function triggerRefresh() {
  if (isTauri) {
    return invoke('trigger_refresh', { demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/refresh${qs(demoParam())}`, { method: 'POST' });
  return res.json();
}

// ─── Data ───

export async function fetchTimeline(repo?: string, scope: string = 'mine') {
  if (isTauri) {
    return invoke('get_timeline', {
      repo: repo || undefined,
      scope,
      demo: isDemoMode() || undefined,
    });
  }
  const params = new URLSearchParams({ scope });
  if (repo) params.set('repo', repo);
  if (isDemoMode()) params.set('demo', 'true');
  const res = await fetchOk(`${API}/api/timeline?${params}`);
  return res.json();
}

export async function fetchPullRequests(repo?: string, status?: string) {
  if (isTauri) {
    return invoke('get_pull_requests', {
      repo: repo || undefined,
      status: status || undefined,
      demo: isDemoMode() || undefined,
    });
  }
  const params = new URLSearchParams();
  if (repo) params.set('repo', repo);
  if (status) params.set('status', status);
  if (isDemoMode()) params.set('demo', 'true');
  const s = params.toString();
  const res = await fetchOk(`${API}/api/pull-requests${s ? '?' + s : ''}`);
  return res.json();
}

export async function fetchBranches(repo?: string) {
  if (isTauri) {
    return invoke('get_branches', {
      repo: repo || undefined,
      demo: isDemoMode() || undefined,
    });
  }
  const params = repo ? `repo=${encodeURIComponent(repo)}` : '';
  const res = await fetchOk(`${API}/api/branches${qs(params, demoParam())}`);
  return res.json();
}

export async function fetchBuilds(repo?: string) {
  if (isTauri) {
    return invoke('get_builds', {
      repo: repo || undefined,
      demo: isDemoMode() || undefined,
    });
  }
  const params = repo ? `repo=${encodeURIComponent(repo)}` : '';
  const res = await fetchOk(`${API}/api/builds${qs(params, demoParam())}`);
  return res.json();
}

export async function fetchSessions(repo?: string) {
  if (isTauri) {
    return invoke('get_sessions', {
      repo: repo || undefined,
      demo: isDemoMode() || undefined,
    });
  }
  const params = repo ? `repo=${encodeURIComponent(repo)}` : '';
  const res = await fetchOk(`${API}/api/sessions${qs(params, demoParam())}`);
  return res.json();
}

export async function fetchSessionTranscript(sessionId: string, limit = 120) {
  if (isTauri) {
    return invoke('get_session_transcript', { session_id: sessionId, limit });
  }
  const params = new URLSearchParams({ limit: String(limit) });
  const res = await fetchOk(`${API}/api/sessions/${encodeURIComponent(sessionId)}/transcript?${params}`);
  return res.json();
}

export async function fetchRepos() {
  if (isTauri) {
    return invoke('get_repos', { demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/repos${qs(demoParam())}`);
  return res.json();
}

// ─── Board ───

export async function fetchBoard() {
  if (isTauri) {
    return invoke('get_board', { demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/board${qs(demoParam())}`);
  return res.json();
}

export async function moveCard(itemId: number, toColumn: string, position?: number) {
  if (isTauri) {
    return invoke('move_board_item', {
      item_id: itemId,
      to_column: toColumn,
      position,
      demo: isDemoMode() || undefined,
    });
  }
  let url = `${API}/api/board/move?item_id=${itemId}&to_column=${toColumn}`;
  if (position !== undefined) url += `&position=${position}`;
  if (isDemoMode()) url += '&demo=true';
  const res = await fetchOk(url, { method: 'POST' });
  return res.json();
}

export async function reorderCards(column: string, itemIds: number[]) {
  if (isTauri) {
    return invoke('reorder_board', { column, item_ids: itemIds, demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/board/reorder${qs(demoParam())}`, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ column, item_ids: itemIds }),
  });
  return res.json();
}

export async function addCard(title: string, column = 'inbox', description = '', priority = 'medium') {
  if (isTauri) {
    return invoke('add_board_item', {
      title,
      column,
      description: description || undefined,
      priority,
      demo: isDemoMode() || undefined,
    });
  }
  const params = new URLSearchParams({ title, column, description, priority });
  if (isDemoMode()) params.set('demo', 'true');
  const res = await fetchOk(`${API}/api/board/add?${params}`, { method: 'POST' });
  return res.json();
}

export async function updateCard(itemId: number, data: Record<string, any>) {
  if (isTauri) {
    return invoke('update_board_item', {
      item_id: itemId,
      data,
      demo: isDemoMode() || undefined,
    });
  }
  const params = isDemoMode() ? '?demo=true' : '';
  const res = await fetchOk(`${API}/api/board/${itemId}${params}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(data),
  });
  return res.json();
}

export async function deleteCard(itemId: number) {
  if (isTauri) {
    return invoke('delete_board_item', {
      item_id: itemId,
      demo: isDemoMode() || undefined,
    });
  }
  const res = await fetchOk(`${API}/api/board/${itemId}${qs(demoParam())}`, { method: 'DELETE' });
  return res.json();
}

// ─── Settings ───

export async function fetchSettings() {
  if (isTauri) {
    return invoke('get_settings', { demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/settings${qs(demoParam())}`);
  return res.json();
}

export async function updateSettings(data: Record<string, string>) {
  if (isTauri) {
    return invoke('update_settings', {
      data,
      demo: isDemoMode() || undefined,
    });
  }
  const res = await fetchOk(`${API}/api/settings${qs(demoParam())}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(data),
  });
  return res.json();
}

// ─── Worktree ───

export async function createWorktree(repoName: string, branchName: string, itemId?: number) {
  if (isTauri) {
    return invoke('create_worktree', {
      repo_name: repoName,
      branch_name: branchName,
      item_id: itemId,
      demo: isDemoMode() || undefined,
    });
  }
  const params = new URLSearchParams({ repo_name: repoName, branch_name: branchName });
  if (itemId) params.set('item_id', String(itemId));
  if (isDemoMode()) params.set('demo', 'true');
  const res = await fetchOk(`${API}/api/worktree/create?${params}`, { method: 'POST' });
  return res.json();
}

// ─── v2: Enriched Data ───

export async function fetchBranchCommits(branchId: number) {
  if (isTauri) {
    return invoke('get_branch_commits', { branch_id: branchId, demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/branches/${branchId}/commits${qs(demoParam())}`);
  return res.json();
}

export async function fetchPrThreads(repoId: number, prId: number) {
  if (isTauri) {
    return invoke('get_pr_threads', { repo_id: repoId, pr_id: prId, demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/pull-requests/${prId}/threads?repo_id=${repoId}${isDemoMode() ? '&demo=true' : ''}`);
  return res.json();
}

export async function fetchBuildForBranch(sourceBranch: string) {
  if (isTauri) {
    return invoke('get_build_for_branch', { source_branch: sourceBranch, demo: isDemoMode() || undefined });
  }
  const res = await fetchOk(`${API}/api/builds/for-branch?branch=${encodeURIComponent(sourceBranch)}${isDemoMode() ? '&demo=true' : ''}`);
  return res.json();
}

export async function fetchBuildTimeline(buildId: number, repoName: string) {
  if (isTauri) {
    return invoke('get_build_timeline', { build_id: buildId, repo_name: repoName });
  }
  const res = await fetchOk(`${API}/api/builds/${buildId}/timeline?repo_name=${encodeURIComponent(repoName)}`);
  return res.json();
}

// ─── v2: Actions ───

export async function approvePr(repoName: string, prId: number) {
  if (isTauri) {
    return invoke('approve_pr', { repo_name: repoName, pr_id: prId });
  }
  const res = await fetchOk(`${API}/api/pull-requests/${prId}/approve?repo_name=${encodeURIComponent(repoName)}`, { method: 'POST' });
  return res.json();
}

export async function resolveThread(repoName: string, prId: number, threadId: number) {
  if (isTauri) {
    return invoke('resolve_thread', { repo_name: repoName, pr_id: prId, thread_id: threadId });
  }
  const res = await fetchOk(`${API}/api/pull-requests/${prId}/threads/${threadId}/resolve?repo_name=${encodeURIComponent(repoName)}`, { method: 'POST' });
  return res.json();
}
// ─── Supervisor ───

export interface ProcessInfo {
  name: string
  command: string
  status: { state: 'stopped' } | { state: 'running'; pid: number } | { state: 'crashed'; exit_code: number } | { state: 'restarting' }
  restart_count: number
  commands: string[]
}

export async function supervisorLoadConfig(path?: string): Promise<string[]> {
  if (isTauri) {
    return invoke('supervisor_load_config', { path: path || null });
  }
  return [];
}

export async function supervisorList(): Promise<ProcessInfo[]> {
  if (isTauri) {
    return invoke('supervisor_list');
  }
  return [];
}

export async function supervisorStart(name: string): Promise<void> {
  if (isTauri) {
    return invoke('supervisor_start', { name });
  }
}

export async function supervisorStop(name: string): Promise<void> {
  if (isTauri) {
    return invoke('supervisor_stop', { name });
  }
}

export async function supervisorRestart(name: string): Promise<void> {
  if (isTauri) {
    return invoke('supervisor_restart', { name });
  }
}

export async function supervisorGetLogs(name: string): Promise<string[]> {
  if (isTauri) {
    return invoke('supervisor_get_logs', { name });
  }
  return [];
}

export async function supervisorRunCommand(name: string, key: string): Promise<string> {
  if (isTauri) {
    return invoke('supervisor_run_command', { name, key });
  }
  return '';
}