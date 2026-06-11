import { useEffect, useState } from 'react'
import { Button, TextInput, FormControl, Flash } from '@primer/react'
import { GitBranchIcon, CheckIcon } from '@primer/octicons-react'
import { setupConfig } from '../api'

interface Props {
  onComplete: () => void
  prefill?: Record<string, string>
}

export default function Setup({ onComplete, prefill }: Props) {
  const [form, setForm] = useState({
    display_name: import.meta.env.VITE_DISPLAY_NAME || '',
    email: import.meta.env.VITE_EMAIL || '',
    user_id: '',
    ado_org: import.meta.env.VITE_ADO_ORG || '',
    ado_project: '',
    ado_project_id: '',
    projects_root: import.meta.env.VITE_PROJECTS_ROOT || '',
    todo_source: '',
    todo_output: '',
  })

  useEffect(() => {
    if (prefill) {
      setForm(prev => ({ ...prev, ...prefill }))
    }
  }, [prefill])
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState('')

  const update = (key: string, val: string) => setForm(prev => ({ ...prev, [key]: val }))

  const handleSubmit = async () => {
    if (!form.display_name || !form.email || !form.ado_org) {
      setError('Name, email, and ADO org are required')
      return
    }
    setSaving(true)
    setError('')
    try {
      const data: any = await setupConfig(form)
      if (data.ok) {
        onComplete()
      } else {
        setError(data.error || 'Setup failed')
      }
    } catch (e: any) {
      setError(e.message)
    }
    setSaving(false)
  }

  return (
    <div style={{ maxWidth: 560, margin: '60px auto', padding: 24 }}>
      <div style={{ textAlign: 'center', marginBottom: 32 }}>
        <GitBranchIcon size={32} fill="#656d76" />
        <h1 style={{ fontSize: 24, fontWeight: 700, marginTop: 8 }}>Welcome to reflog</h1>
        <p style={{ color: '#656d76', fontSize: 14 }}>Let's set up your local dashboard. This only runs once.</p>
      </div>

      {error && <Flash variant="danger" style={{ marginBottom: 16 }}>{error}</Flash>}

      <div style={{ display: 'flex', flexDirection: 'column', gap: 20 }}>
        <div style={{ fontSize: 12, fontWeight: 600, color: '#8b949e', textTransform: 'uppercase', letterSpacing: 0.5 }}>You</div>

        <FormControl>
          <FormControl.Label>Display name</FormControl.Label>
          <TextInput value={form.display_name} onChange={(e: any) => update('display_name', e.target.value)} placeholder="Your Name" block />
        </FormControl>

        <FormControl>
          <FormControl.Label>Email</FormControl.Label>
          <TextInput value={form.email} onChange={(e: any) => update('email', e.target.value)} placeholder="you@example.com" block />
        </FormControl>

        <div style={{ fontSize: 12, fontWeight: 600, color: '#8b949e', textTransform: 'uppercase', letterSpacing: 0.5, marginTop: 8 }}>Azure DevOps</div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <FormControl>
            <FormControl.Label>ADO Organization</FormControl.Label>
            <TextInput value={form.ado_org} onChange={(e: any) => update('ado_org', e.target.value)} placeholder="myorg" block />
          </FormControl>
          <FormControl>
            <FormControl.Label>ADO Project</FormControl.Label>
            <TextInput value={form.ado_project} onChange={(e: any) => update('ado_project', e.target.value)} placeholder="MyProject" block />
          </FormControl>
        </div>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <FormControl>
            <FormControl.Label>ADO User ID (GUID)</FormControl.Label>
            <FormControl.Caption>See the README to fetch this</FormControl.Caption>
            <TextInput value={form.user_id} onChange={(e: any) => update('user_id', e.target.value)} placeholder="00000000-0000-0000-0000-000000000000" block />
          </FormControl>
          <FormControl>
            <FormControl.Label>Project ID (GUID)</FormControl.Label>
            <FormControl.Caption>Optional — needed for pipeline queries</FormControl.Caption>
            <TextInput value={form.ado_project_id} onChange={(e: any) => update('ado_project_id', e.target.value)} placeholder="00000000-0000-0000-0000-000000000000" block />
          </FormControl>
        </div>

        <div style={{ fontSize: 12, fontWeight: 600, color: '#8b949e', textTransform: 'uppercase', letterSpacing: 0.5, marginTop: 8 }}>Paths</div>

        <FormControl>
          <FormControl.Label>Projects root</FormControl.Label>
          <FormControl.Caption>Parent directory containing your repo checkouts</FormControl.Caption>
          <TextInput value={form.projects_root} onChange={(e: any) => update('projects_root', e.target.value)} placeholder="~/Projects" block />
        </FormControl>

        <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
          <FormControl>
            <FormControl.Label>Todo source (optional)</FormControl.Label>
            <TextInput value={form.todo_source} onChange={(e: any) => update('todo_source', e.target.value)} placeholder="path/to/Todo.md" block />
          </FormControl>
          <FormControl>
            <FormControl.Label>Board output (optional)</FormControl.Label>
            <TextInput value={form.todo_output} onChange={(e: any) => update('todo_output', e.target.value)} placeholder="path/to/control-center.md" block />
          </FormControl>
        </div>

        <div style={{ paddingTop: 12 }}>
          <Button variant="primary" onClick={handleSubmit} disabled={saving} leadingVisual={CheckIcon} block>
            {saving ? 'Setting up...' : 'Complete Setup'}
          </Button>
        </div>

        <p style={{ fontSize: 11, color: '#8b949e', textAlign: 'center' }}>
          You can edit these anytime in Settings. Repos are added via config.yaml.
        </p>
      </div>
    </div>
  )
}
