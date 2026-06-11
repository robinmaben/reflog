import { useEffect, useState } from 'react'
import { Button, Flash, FormControl, SegmentedControl } from '@primer/react'
import { CheckIcon } from '@primer/octicons-react'
import { fetchSettings, updateSettings, fetchStatus, setupConfig } from '../api'

const DEFAULTS: Record<string, string> = {
  display_name: import.meta.env.VITE_DISPLAY_NAME || '',
  email: import.meta.env.VITE_EMAIL || '',
  ado_org: import.meta.env.VITE_ADO_ORG || '',
  projects_root: import.meta.env.VITE_PROJECTS_ROOT || '',
}

const SETTINGS_DEFAULTS: Record<string, string> = {
  branch_prefix: import.meta.env.VITE_BRANCH_PREFIX || '',
}

export default function Settings() {
  const [settings, setSettings] = useState<Record<string, string>>({})
  const [config, setConfig] = useState<Record<string, string>>({})
  const [saved, setSaved] = useState(false)
  const [loading, setLoading] = useState(true)

  useEffect(() => {
    Promise.all([
      fetchSettings(),
      fetchStatus(),
    ]).then(([s, status]: [any, any]) => {
      setSettings({ ...SETTINGS_DEFAULTS, ...s })
      setConfig({ ...DEFAULTS, ...(status.current || {}) })
      setLoading(false)
    })
  }, [])

  const handleChange = (key: string, value: string) => {
    setSettings(prev => ({ ...prev, [key]: value }))
    setSaved(false)
  }

  const handleConfigChange = (key: string, value: string) => {
    setConfig(prev => ({ ...prev, [key]: value }))
    setSaved(false)
  }

  const handleSave = async () => {
    // Save UI settings
    await updateSettings(settings)
    // Save config via setup endpoint (idempotent)
    await setupConfig(config)
    setSaved(true)
    setTimeout(() => setSaved(false), 3000)
  }

  if (loading) return <div style={{ padding: 24, color: '#8b949e' }}>Loading...</div>

  return (
    <div style={{ maxWidth: 760, margin: '0 auto', padding: 24, flex: 1, overflowY: 'auto', minHeight: 0, height: 'calc(100vh - 41px)' }}>
      <h2 style={{ fontSize: 18, marginBottom: 4 }}>Settings</h2>
      <p style={{ fontSize: 13, color: '#656d76', marginBottom: 24 }}>All configuration in one place. Changes are saved to config.yaml and the settings database.</p>

      {saved && <Flash variant="success" style={{ marginBottom: 16 }}><CheckIcon size={16} /> Settings saved</Flash>}

      <div style={{ display: 'flex', flexDirection: 'column', gap: 28 }}>

        {/* ── Identity ── */}
        <fieldset style={{ border: '1px solid #d1d9e0', borderRadius: 8, padding: 20, margin: 0 }}>
          <legend style={{ fontSize: 12, fontWeight: 600, color: '#656d76', textTransform: 'uppercase', letterSpacing: 0.5, padding: '0 8px' }}>Identity</legend>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
              <FormControl>
                <FormControl.Label>Display name</FormControl.Label>
                <input type="text" className="settings-input" value={config.display_name || ''} onChange={e => handleConfigChange('display_name', e.target.value)} placeholder="Your Name" />
              </FormControl>
              <FormControl>
                <FormControl.Label>Email</FormControl.Label>
                <input type="text" className="settings-input" value={config.email || ''} onChange={e => handleConfigChange('email', e.target.value)} placeholder="you@example.com" />
              </FormControl>
            </div>
          </div>
        </fieldset>

        {/* ── Azure DevOps ── */}
        <fieldset style={{ border: '1px solid #d1d9e0', borderRadius: 8, padding: 20, margin: 0 }}>
          <legend style={{ fontSize: 12, fontWeight: 600, color: '#656d76', textTransform: 'uppercase', letterSpacing: 0.5, padding: '0 8px' }}>Azure DevOps</legend>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
              <FormControl>
                <FormControl.Label>Organization</FormControl.Label>
                <input type="text" className="settings-input" value={config.ado_org || ''} onChange={e => handleConfigChange('ado_org', e.target.value)} placeholder="myorg" />
              </FormControl>
              <FormControl>
                <FormControl.Label>Project</FormControl.Label>
                <input type="text" className="settings-input" value={config.ado_project || ''} onChange={e => handleConfigChange('ado_project', e.target.value)} placeholder="MyProject" />
              </FormControl>
            </div>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
              <FormControl>
                <FormControl.Label>User ID (GUID)</FormControl.Label>
                <input type="text" className="settings-input mono" value={config.user_id || ''} onChange={e => handleConfigChange('user_id', e.target.value)} placeholder="00000000-0000-0000-0000-000000000000" />
              </FormControl>
              <FormControl>
                <FormControl.Label>Project ID (GUID)</FormControl.Label>
                <input type="text" className="settings-input mono" value={config.ado_project_id || ''} onChange={e => handleConfigChange('ado_project_id', e.target.value)} placeholder="00000000-0000-0000-0000-000000000000" />
              </FormControl>
            </div>
          </div>
        </fieldset>

        {/* ── Paths ── */}
        <fieldset style={{ border: '1px solid #d1d9e0', borderRadius: 8, padding: 20, margin: 0 }}>
          <legend style={{ fontSize: 12, fontWeight: 600, color: '#656d76', textTransform: 'uppercase', letterSpacing: 0.5, padding: '0 8px' }}>Paths</legend>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <FormControl>
              <FormControl.Label>Projects root</FormControl.Label>
              <FormControl.Caption>Parent directory containing your repo checkouts</FormControl.Caption>
              <input type="text" className="settings-input mono" value={config.projects_root || ''} onChange={e => handleConfigChange('projects_root', e.target.value)} placeholder="~/Projects" />
            </FormControl>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
              <FormControl>
                <FormControl.Label>Todo source</FormControl.Label>
                <input type="text" className="settings-input mono" value={config.todo_source || ''} onChange={e => handleConfigChange('todo_source', e.target.value)} placeholder="path/to/Todo.md" />
              </FormControl>
              <FormControl>
                <FormControl.Label>Board output</FormControl.Label>
                <input type="text" className="settings-input mono" value={config.todo_output || ''} onChange={e => handleConfigChange('todo_output', e.target.value)} placeholder="path/to/tasks.md" />
              </FormControl>
            </div>
          </div>
        </fieldset>

        {/* ── Preferences ── */}
        <fieldset style={{ border: '1px solid #d1d9e0', borderRadius: 8, padding: 20, margin: 0 }}>
          <legend style={{ fontSize: 12, fontWeight: 600, color: '#656d76', textTransform: 'uppercase', letterSpacing: 0.5, padding: '0 8px' }}>Preferences</legend>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <FormControl>
              <FormControl.Label>Default branch prefix</FormControl.Label>
              <input type="text" className="settings-input mono" value={settings.branch_prefix || ''} onChange={e => handleChange('branch_prefix', e.target.value)} placeholder="users/yourname/" />
            </FormControl>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
              <FormControl>
                <FormControl.Label>Theme</FormControl.Label>
                <SegmentedControl aria-label="Theme" onChange={(i: number) => handleChange('theme', ['day', 'night', 'auto'][i])}>
                  <SegmentedControl.Button selected={settings.theme === 'day'}>Light</SegmentedControl.Button>
                  <SegmentedControl.Button selected={settings.theme === 'night'}>Dark</SegmentedControl.Button>
                  <SegmentedControl.Button selected={settings.theme === 'auto'}>Auto</SegmentedControl.Button>
                </SegmentedControl>
              </FormControl>
              <FormControl>
                <FormControl.Label>Layout</FormControl.Label>
                <SegmentedControl aria-label="Layout" onChange={(i: number) => handleChange('force_wide', i === 1 ? 'true' : 'false')}>
                  <SegmentedControl.Button selected={settings.force_wide !== 'true'}>Responsive</SegmentedControl.Button>
                  <SegmentedControl.Button selected={settings.force_wide === 'true'}>Force wide</SegmentedControl.Button>
                </SegmentedControl>
              </FormControl>
            </div>
          </div>
        </fieldset>

        {/* ── Data ── */}
        <fieldset style={{ border: '1px solid #d1d9e0', borderRadius: 8, padding: 20, margin: 0 }}>
          <legend style={{ fontSize: 12, fontWeight: 600, color: '#656d76', textTransform: 'uppercase', letterSpacing: 0.5, padding: '0 8px' }}>Data</legend>
          <div style={{ display: 'flex', flexDirection: 'column', gap: 16 }}>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 16 }}>
              <FormControl>
                <FormControl.Label>Max history (days)</FormControl.Label>
                <FormControl.Caption>How far back to fetch PRs, builds, etc.</FormControl.Caption>
                <input type="number" className="settings-input" value={settings.max_days || '90'} onChange={e => handleChange('max_days', e.target.value)} min="7" max="365" />
              </FormControl>
              <FormControl>
                <FormControl.Label>Auto-clear cache (days)</FormControl.Label>
                <FormControl.Caption>Remove DB entries older than this. 0 = never.</FormControl.Caption>
                <input type="number" className="settings-input" value={settings.cache_clear_days || '0'} onChange={e => handleChange('cache_clear_days', e.target.value)} min="0" max="365" />
              </FormControl>
            </div>
          </div>
        </fieldset>

        <div style={{ display: 'flex', gap: 8 }}>
          <Button variant="primary" onClick={handleSave} leadingVisual={CheckIcon}>Save all settings</Button>
        </div>
      </div>
    </div>
  )
}
