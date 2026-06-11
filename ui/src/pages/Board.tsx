import { useEffect, useState } from 'react'
import {
  DndContext,
  DragOverlay,
  PointerSensor,
  TouchSensor,
  useSensor,
  useSensors,
  closestCorners,
  useDroppable,
} from '@dnd-kit/core'
import type { DragEndEvent, DragOverEvent, DragStartEvent } from '@dnd-kit/core'
import { SortableContext, verticalListSortingStrategy, useSortable } from '@dnd-kit/sortable'
import { CSS } from '@dnd-kit/utilities'
import { Button, FormControl, Dialog } from '@primer/react'
import { PlusIcon, GitPullRequestIcon, GitBranchIcon } from '@primer/octicons-react'
import { fetchBoard, moveCard, reorderCards, addCard, updateCard, deleteCard } from '../api'

type ColumnId = 'inbox' | 'today' | 'in_progress' | 'to_be_released' | 'done'
const COLUMNS: ColumnId[] = ['inbox', 'today', 'in_progress', 'to_be_released', 'done']

const columnConfig: Record<ColumnId, { title: string; color: string }> = {
  inbox: { title: 'Inbox', color: '#8b949e' },
  today: { title: 'Today', color: '#388bfd' },
  in_progress: { title: 'In Progress', color: '#a371f7' },
  to_be_released: { title: 'To Be Released', color: '#f0883e' },
  done: { title: 'Done', color: '#238636' },
}

const priorityConfig: Record<string, { label: string; color: string }> = {
  low: { label: 'Low', color: '#8b949e' },
  medium: { label: 'Medium', color: '#388bfd' },
  high: { label: 'High', color: '#f0883e' },
  urgent: { label: 'Urgent', color: '#f85149' },
}

const buildStatusConfig: Record<string, { label: string; color: string }> = {
  success: { label: 'Success', color: '#238636' },
  failure: { label: 'Failed', color: '#f85149' },
  running: { label: 'Running', color: '#388bfd' },
  pending: { label: 'Pending', color: '#f0883e' },
}

// ─── Sortable Task Card ───
function TaskCard({ task, onEdit, onDelete: _onDelete }: { task: any; onEdit: (t: any) => void; onDelete: (id: number) => void }) {
  const { attributes, listeners, setNodeRef, transform, transition, isDragging } = useSortable({ id: `task-${task.id}` })
  const style = { transform: CSS.Transform.toString(transform), transition, opacity: isDragging ? 0.5 : 1 }
  const prio = priorityConfig[task.priority] || priorityConfig.medium

  return (
    <div ref={setNodeRef} style={style} {...attributes} {...listeners}
      className="task-card" onDoubleClick={() => onEdit(task)}>
      {/* Priority bar */}
      <div style={{ position: 'absolute', left: 0, top: 8, bottom: 8, width: 3, borderRadius: '0 3px 3px 0', background: prio.color }} />

      <div style={{ paddingLeft: 8 }}>
        {/* Labels */}
        {task.labels && (() => {
          try {
            const labels = JSON.parse(task.labels)
            if (Array.isArray(labels) && labels.length > 0) {
              return (
                <div style={{ display: 'flex', gap: 4, flexWrap: 'wrap', marginBottom: 6 }}>
                  {labels.map((l: string, i: number) => (
                    <span key={i} style={{ fontSize: 10, padding: '1px 6px', borderRadius: 10, border: '1px solid #d1d9e0', color: '#656d76', background: '#f6f8fa' }}>{l}</span>
                  ))}
                </div>
              )
            }
          } catch { /* ignore */ }
          return null
        })()}

        {/* Title */}
        <div style={{ fontSize: 13, fontWeight: 500, lineHeight: 1.4, marginBottom: 4, color: '#1f2328' }}>{task.title}</div>

        {/* Description */}
        {task.description && (
          <p style={{ fontSize: 11, color: '#656d76', lineHeight: 1.4, marginBottom: 6, display: '-webkit-box', WebkitLineClamp: 2, WebkitBoxOrient: 'vertical', overflow: 'hidden', margin: '0 0 6px' }}>
            {task.description}
          </p>
        )}

        {/* PR section */}
        {task.pr_id && (
          <div style={{ border: '1px solid #e8ebef', borderRadius: 6, padding: '6px 8px', marginBottom: 6, background: '#f6f8fa' }}>
            <div style={{ display: 'flex', alignItems: 'center', gap: 5, fontSize: 12 }}>
              <GitPullRequestIcon size={14} fill="#1a7f37" />
              <span style={{ fontWeight: 600 }}>#{task.pr_id}</span>
              {task.build_status && (
                <span style={{ marginLeft: 'auto', fontSize: 10, fontWeight: 600, color: buildStatusConfig[task.build_status]?.color || '#8b949e' }}>
                  {task.build_status === 'running' ? '⟳ ' : task.build_status === 'success' ? '✓ ' : task.build_status === 'failure' ? '✕ ' : ''}
                  {buildStatusConfig[task.build_status]?.label || task.build_status}
                </span>
              )}
            </div>
            {task.branch && (
              <div style={{ display: 'flex', alignItems: 'center', gap: 4, marginTop: 4, fontSize: 10, color: '#656d76' }}>
                <GitBranchIcon size={10} />
                <code style={{ background: '#eef1f5', padding: '1px 4px', borderRadius: 3, fontFamily: 'SFMono-Regular, Consolas, monospace' }}>{task.branch}</code>
              </div>
            )}
          </div>
        )}

        {/* Footer */}
        <div style={{ display: 'flex', alignItems: 'center', justifyContent: 'space-between' }}>
          <span style={{ fontSize: 11, color: '#8b949e' }}>{task.repo_name || ''}</span>
          {task.assignee && (
            <div style={{ width: 22, height: 22, borderRadius: '50%', background: '#ddf4ff', display: 'flex', alignItems: 'center', justifyContent: 'center', fontSize: 10, fontWeight: 600, color: '#0969da' }}>
              {task.assignee.charAt(0).toUpperCase()}
            </div>
          )}
        </div>
      </div>
    </div>
  )
}

// ─── Droppable Column ───
function KanbanColumn({ id, items, onAddTask, onEdit, onDelete }: {
  id: ColumnId; items: any[]; onAddTask: (col: ColumnId) => void; onEdit: (t: any) => void; onDelete: (id: number) => void
}) {
  const { setNodeRef, isOver } = useDroppable({ id })
  const config = columnConfig[id]

  return (
    <div style={{
      flex: 1, minWidth: 220, display: 'flex', flexDirection: 'column',
      border: '1px solid #d1d9e0', borderRadius: 8, background: '#fff',
      boxShadow: isOver ? '0 0 0 2px #388bfd' : 'none',
      transition: 'box-shadow 0.15s',
    }}>
      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', gap: 8, padding: '10px 12px', borderBottom: '1px solid #e8ebef' }}>
        <span style={{ width: 10, height: 10, borderRadius: '50%', background: config.color, flexShrink: 0 }} />
        <span style={{ fontSize: 13, fontWeight: 600, flex: 1 }}>{config.title}</span>
        <span style={{ fontSize: 12, color: '#656d76', background: '#f0f2f5', borderRadius: 10, padding: '1px 7px', fontWeight: 500 }}>{items.length}</span>
        <span onClick={() => onAddTask(id)} style={{ cursor: 'pointer', fontSize: 18, color: '#8b949e', lineHeight: 1 }} title={`Add to ${config.title}`}>+</span>
      </div>

      {/* Cards */}
      <div ref={setNodeRef} style={{ flex: 1, overflow: 'auto', padding: 8, display: 'flex', flexDirection: 'column', gap: 8, minHeight: 120 }}>
        <SortableContext items={items.map(t => `task-${t.id}`)} strategy={verticalListSortingStrategy}>
          {items.map(item => (
            <TaskCard key={item.id} task={item} onEdit={onEdit} onDelete={onDelete} />
          ))}
        </SortableContext>
        {items.length === 0 && (
          <div style={{ flex: 1, display: 'flex', alignItems: 'center', justifyContent: 'center', color: '#8b949e', fontSize: 12, padding: 24 }}>No tasks</div>
        )}
      </div>
    </div>
  )
}

// ─── Main Board ───
export default function Board() {
  const [board, setBoard] = useState<Record<ColumnId, any[]>>({ inbox: [], today: [], in_progress: [], to_be_released: [], done: [] })
  const [, setLoading] = useState(true)
  const [activeTask, setActiveTask] = useState<any>(null)

  // Dialogs
  const [showAdd, setShowAdd] = useState(false)
  const [addCol, setAddCol] = useState<ColumnId>('inbox')
  const [addTitle, setAddTitle] = useState('')
  const [addDesc, setAddDesc] = useState('')
  const [addPriority, setAddPriority] = useState('medium')

  const [editItem, setEditItem] = useState<any>(null)
  const [editTitle, setEditTitle] = useState('')
  const [editDesc, setEditDesc] = useState('')
  const [editPriority, setEditPriority] = useState('medium')
  const [editColumn, setEditColumn] = useState<ColumnId>('inbox')

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 8 } }),
    useSensor(TouchSensor, { activationConstraint: { delay: 200, tolerance: 5 } }),
  )

  const reload = () => { setLoading(true); fetchBoard().then(b => { setBoard(b as any); setLoading(false) }) }
  useEffect(() => { reload() }, [])
  useEffect(() => {
    window.addEventListener('reflog:refreshed', reload)
    return () => window.removeEventListener('reflog:refreshed', reload)
  }, [])

  // ─── Drag handlers ───
  const findTask = (id: string): { task: any; col: ColumnId } | null => {
    const taskId = parseInt(id.replace('task-', ''), 10)
    for (const col of COLUMNS) {
      const task = board[col]?.find((t: any) => t.id === taskId)
      if (task) return { task, col }
    }
    return null
  }

  const handleDragStart = (event: DragStartEvent) => {
    const found = findTask(String(event.active.id))
    setActiveTask(found?.task || null)
  }

  const handleDragOver = (event: DragOverEvent) => {
    const { active, over } = event
    if (!over) return
    const activeResult = findTask(String(active.id))
    if (!activeResult) return

    // Determine target column
    let targetCol: ColumnId | null = null
    let overIndex = -1
    if (COLUMNS.includes(over.id as ColumnId)) {
      targetCol = over.id as ColumnId
    } else {
      const overResult = findTask(String(over.id))
      if (overResult) {
        targetCol = overResult.col
        overIndex = board[overResult.col]?.findIndex((t: any) => t.id === overResult.task.id) ?? -1
      }
    }

    if (!targetCol) return

    if (targetCol !== activeResult.col) {
      // Move between columns locally for visual feedback
      setBoard(prev => {
        const newBoard = { ...prev }
        newBoard[activeResult.col] = prev[activeResult.col].filter((t: any) => t.id !== activeResult.task.id)
        const targetItems = [...prev[targetCol!]]
        if (overIndex >= 0) {
          targetItems.splice(overIndex, 0, activeResult.task)
        } else {
          targetItems.push(activeResult.task)
        }
        newBoard[targetCol!] = targetItems
        return newBoard
      })
    } else {
      // Reorder within the same column
      if (overIndex < 0) return
      const activeIndex = board[targetCol]?.findIndex((t: any) => t.id === activeResult.task.id) ?? -1
      if (activeIndex < 0 || activeIndex === overIndex) return
      setBoard(prev => {
        const items = [...prev[targetCol!]]
        const [moved] = items.splice(activeIndex, 1)
        items.splice(overIndex, 0, moved)
        return { ...prev, [targetCol!]: items }
      })
    }
  }

  const handleDragEnd = async (event: DragEndEvent) => {
    setActiveTask(null)
    const { active, over } = event
    if (!over) return

    const taskId = parseInt(String(active.id).replace('task-', ''), 10)
    let targetCol: ColumnId | null = null

    if (COLUMNS.includes(over.id as ColumnId)) {
      targetCol = over.id as ColumnId
    } else {
      const overResult = findTask(String(over.id))
      if (overResult) targetCol = overResult.col
    }

    if (!targetCol) return

    // Persist the new order for the target column
    const newIds = (board[targetCol] || []).map((t: any) => t.id)
    await reorderCards(targetCol, newIds)

    // If item moved to a different column, also update the column
    const originalResult = findTask(String(active.id))
    if (!originalResult || originalResult.col !== targetCol) {
      await moveCard(taskId, targetCol, newIds.indexOf(taskId))
    }

    reload()
  }

  // ─── Task CRUD ───
  const handleAdd = async () => {
    if (!addTitle.trim()) return
    await addCard(addTitle.trim(), addCol, addDesc.trim(), addPriority)
    setAddTitle(''); setAddDesc(''); setAddPriority('medium'); setShowAdd(false)
    reload()
  }

  const openAddForColumn = (col: ColumnId) => { setAddCol(col); setAddTitle(''); setAddDesc(''); setAddPriority('medium'); setShowAdd(true) }
  const openEdit = (item: any) => { setEditItem(item); setEditTitle(item.title); setEditDesc(item.description || ''); setEditPriority(item.priority || 'medium'); setEditColumn(item.board_column) }

  const handleSaveEdit = async () => {
    if (!editItem) return
    await updateCard(editItem.id, { title: editTitle, description: editDesc || null, priority: editPriority, board_column: editColumn })
    setEditItem(null); reload()
  }

  const handleDelete = async (id: number) => { await deleteCard(id); reload() }

  return (
    <div style={{ height: 'calc(100vh - 41px)', display: 'flex', flexDirection: 'column', overflow: 'hidden' }}>
      {/* Header */}
      <div style={{ display: 'flex', alignItems: 'center', padding: '10px 16px', borderBottom: '1px solid #d1d9e0', flexShrink: 0, gap: 12 }}>
        <span style={{ fontSize: 14, fontWeight: 600 }}>Tasks</span>
        <div style={{ flex: 1 }} />
        <Button size="small" leadingVisual={PlusIcon} onClick={() => openAddForColumn('inbox')}>Add task</Button>
      </div>

      {/* Kanban */}
      <div style={{ flex: 1, overflow: 'auto', padding: 12 }}>
        <DndContext sensors={sensors} collisionDetection={closestCorners} onDragStart={handleDragStart} onDragOver={handleDragOver} onDragEnd={handleDragEnd}>
          <div style={{ display: 'flex', gap: 12, height: '100%', minWidth: 'min-content' }}>
            {COLUMNS.map(col => (
              <KanbanColumn key={col} id={col} items={board[col] || []} onAddTask={openAddForColumn} onEdit={openEdit} onDelete={handleDelete} />
            ))}
          </div>

          <DragOverlay>
            {activeTask && (
              <div className="task-card" style={{ boxShadow: '0 4px 16px rgba(0,0,0,0.12)', transform: 'rotate(2deg)' }}>
                <div style={{ paddingLeft: 8 }}>
                  <div style={{ fontSize: 13, fontWeight: 500, color: '#1f2328' }}>{activeTask.title}</div>
                </div>
              </div>
            )}
          </DragOverlay>
        </DndContext>
      </div>

      {/* Add dialog */}
      {showAdd && (
        <Dialog title="Add Task" onClose={() => setShowAdd(false)} width="medium">
          <div style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 16 }}>
            <FormControl>
              <FormControl.Label>Title</FormControl.Label>
              <input type="text" className="settings-input" value={addTitle} onChange={e => setAddTitle(e.target.value)}
                placeholder="What needs to be done?" autoFocus onKeyDown={e => e.key === 'Enter' && handleAdd()} />
            </FormControl>
            <FormControl>
              <FormControl.Label>Description</FormControl.Label>
              <textarea className="settings-input" value={addDesc} onChange={e => setAddDesc(e.target.value)}
                placeholder="Optional details..." rows={3} style={{ resize: 'vertical' }} />
            </FormControl>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
              <FormControl>
                <FormControl.Label>Column</FormControl.Label>
                <select className="settings-input" value={addCol} onChange={e => setAddCol(e.target.value as ColumnId)}>
                  {COLUMNS.map(c => <option key={c} value={c}>{columnConfig[c].title}</option>)}
                </select>
              </FormControl>
              <FormControl>
                <FormControl.Label>Priority</FormControl.Label>
                <select className="settings-input" value={addPriority} onChange={e => setAddPriority(e.target.value)}>
                  {Object.entries(priorityConfig).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
                </select>
              </FormControl>
            </div>
            <div style={{ display: 'flex', justifyContent: 'flex-end', gap: 8 }}>
              <Button onClick={() => setShowAdd(false)}>Cancel</Button>
              <Button variant="primary" onClick={handleAdd} disabled={!addTitle.trim()}>Add task</Button>
            </div>
          </div>
        </Dialog>
      )}

      {/* Edit dialog */}
      {editItem && (
        <Dialog title="Edit Task" onClose={() => setEditItem(null)} width="medium">
          <div style={{ padding: 16, display: 'flex', flexDirection: 'column', gap: 16 }}>
            <FormControl>
              <FormControl.Label>Title</FormControl.Label>
              <input type="text" className="settings-input" value={editTitle} onChange={e => setEditTitle(e.target.value)} />
            </FormControl>
            <FormControl>
              <FormControl.Label>Description</FormControl.Label>
              <textarea className="settings-input" value={editDesc} onChange={e => setEditDesc(e.target.value)} rows={3} style={{ resize: 'vertical' }} />
            </FormControl>
            <div style={{ display: 'grid', gridTemplateColumns: '1fr 1fr', gap: 12 }}>
              <FormControl>
                <FormControl.Label>Status</FormControl.Label>
                <select className="settings-input" value={editColumn} onChange={e => setEditColumn(e.target.value as ColumnId)}>
                  {COLUMNS.map(c => <option key={c} value={c}>{columnConfig[c].title}</option>)}
                </select>
              </FormControl>
              <FormControl>
                <FormControl.Label>Priority</FormControl.Label>
                <select className="settings-input" value={editPriority} onChange={e => setEditPriority(e.target.value)}>
                  {Object.entries(priorityConfig).map(([k, v]) => <option key={k} value={k}>{v.label}</option>)}
                </select>
              </FormControl>
            </div>
            {editItem.pr_id && (
              <div style={{ fontSize: 12, color: '#656d76', padding: '8px 10px', background: '#f6f8fa', borderRadius: 6, border: '1px solid #e8ebef' }}>
                <GitPullRequestIcon size={14} fill="#1a7f37" /> PR #{editItem.pr_id}
                {editItem.branch && <span> · <code style={{ fontSize: 11 }}>{editItem.branch}</code></span>}
              </div>
            )}
            <div style={{ display: 'flex', justifyContent: 'space-between' }}>
              <Button variant="danger" onClick={() => { handleDelete(editItem.id); setEditItem(null) }}>Delete</Button>
              <div style={{ display: 'flex', gap: 8 }}>
                <Button onClick={() => setEditItem(null)}>Cancel</Button>
                <Button variant="primary" onClick={handleSaveEdit}>Save Changes</Button>
              </div>
            </div>
          </div>
        </Dialog>
      )}
    </div>
  )
}
