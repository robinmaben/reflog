export function timeAgo(iso: string | null): string {
  if (!iso) return '';
  try {
    let s = iso;
    if (!s.includes('T') && !s.includes('Z')) return '';
    if (s.endsWith('Z')) s = s.slice(0, -1) + '+00:00';
    const dt = new Date(s);
    if (isNaN(dt.getTime())) return '';
    const now = Date.now();
    const diff = now - dt.getTime();
    if (diff < 0) return 'just now';
    const mins = Math.floor(diff / 60000);
    if (mins < 1) return 'just now';
    if (mins < 60) return `${mins}m ago`;
    const hours = Math.floor(mins / 60);
    if (hours < 48) return `${hours}h ago`;
    const days = Math.floor(hours / 24);
    return `${days}d ago`;
  } catch {
    return '';
  }
}

export function groupByDay(events: Array<{ timestamp: string | null }>): Map<string, typeof events> {
  const groups = new Map<string, typeof events>();
  const today = new Date().toDateString();
  const yesterday = new Date(Date.now() - 86400000).toDateString();

  for (const e of events) {
    if (!e.timestamp) continue;
    const d = new Date(e.timestamp);
    if (isNaN(d.getTime())) continue;
    const ds = d.toDateString();
    const label = ds === today ? 'Today' : ds === yesterday ? 'Yesterday' : d.toLocaleDateString('en-US', { weekday: 'long', month: 'short', day: 'numeric' });
    if (!groups.has(label)) groups.set(label, []);
    groups.get(label)!.push(e);
  }
  return groups;
}
