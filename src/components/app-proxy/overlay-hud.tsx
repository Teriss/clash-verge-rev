import { useCallback, useEffect, useMemo, useRef, useState } from 'react'

import {
  getCurrentOverlayWindowLabel,
  subscribeAppProxyOverlayState,
} from '@/services/bus/app-proxy-overlay'
import {
  type AppProxyOverlayStateView,
  type AppProxyRuleMode,
  getAppProxyOverlayState,
  getProxyView,
  setAppProxyOverlayExpanded,
  setAppProxyRuleTarget,
  toggleAppProxyRuleDirect,
} from '@/services/cmds'

interface NodeChoice {
  kind: 'rules' | 'group' | 'node'
  name: string
  meta?: string
}

const formatRate = (bps?: number | null): string => {
  if (typeof bps !== 'number' || !Number.isFinite(bps) || bps <= 0) {
    return '0B/s'
  }
  const units = ['B/s', 'K/s', 'M/s', 'G/s']
  let val = bps
  let idx = 0
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024
    idx += 1
  }
  const fixed = val >= 100 || idx === 0 ? Math.round(val) : val.toFixed(1)
  return `${fixed}${units[idx]}`
}

const formatBytes = (bytes?: number | null): string => {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes <= 0) {
    return '0B'
  }
  const units = ['B', 'K', 'M', 'G']
  let val = bytes
  let idx = 0
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024
    idx += 1
  }
  const fixed = val >= 100 || idx === 0 ? Math.round(val) : val.toFixed(1)
  return `${fixed}${units[idx]}`
}

const parseHexRgb = (hex?: string | null): [number, number, number] => {
  const cleaned = (hex ?? '').trim().replace(/^#/, '')
  if (/^[0-9a-fA-F]{6}$/.test(cleaned)) {
    return [
      Number.parseInt(cleaned.slice(0, 2), 16),
      Number.parseInt(cleaned.slice(2, 4), 16),
      Number.parseInt(cleaned.slice(4, 6), 16),
    ]
  }
  if (/^[0-9a-fA-F]{3}$/.test(cleaned)) {
    return [
      Number.parseInt(cleaned[0] + cleaned[0], 16),
      Number.parseInt(cleaned[1] + cleaned[1], 16),
      Number.parseInt(cleaned[2] + cleaned[2], 16),
    ]
  }
  return [255, 255, 255]
}

const isZhLocale = (locale: string) => locale.toLowerCase().startsWith('zh')

const SwapIcon = () => (
  <svg
    width="11"
    height="11"
    viewBox="0 0 16 16"
    fill="none"
    aria-hidden="true"
  >
    <path
      d="M3 5.5H13M13 5.5L10.2 2.8M13 5.5L10.2 8.2M13 10.5H3M3 10.5L5.8 7.8M3 10.5L5.8 13.2"
      stroke="currentColor"
      strokeWidth="1.6"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
)

const ChevronIcon = ({ rotated }: { rotated: boolean }) => (
  <svg
    className={`hud-chevron${rotated ? ' rotated' : ''}`}
    width="10"
    height="10"
    viewBox="0 0 16 16"
    fill="none"
    aria-hidden="true"
  >
    <path
      d="M4 6L8 10L12 6"
      stroke="currentColor"
      strokeWidth="1.8"
      strokeLinecap="round"
      strokeLinejoin="round"
    />
  </svg>
)

export const AppProxyOverlayHud = () => {
  const labelRef = useRef<string>('')
  const searchInputRef = useRef<HTMLInputElement | null>(null)
  const [state, setState] = useState<AppProxyOverlayStateView | null>(null)
  const [toggling, setToggling] = useState(false)
  const [pickerOpen, setPickerOpen] = useState(false)
  const [loadingNodes, setLoadingNodes] = useState(false)
  const [nodes, setNodes] = useState<NodeChoice[]>([])
  const [search, setSearch] = useState('')

  const closePicker = useCallback(() => {
    setPickerOpen(false)
    setSearch('')
    if (labelRef.current) {
      void setAppProxyOverlayExpanded(labelRef.current, false).catch(() => {})
    }
  }, [])

  const openPicker = useCallback(async () => {
    const label = labelRef.current || getCurrentOverlayWindowLabel()
    labelRef.current = label
    setPickerOpen(true)
    setSearch('')
    setLoadingNodes(true)
    void setAppProxyOverlayExpanded(label, true).catch(() => {})

    try {
      const view = await getProxyView()
      const items: NodeChoice[] = []
      const seen = new Set<string>()
      for (const group of view.groups) {
        if (seen.has(group.name)) continue
        seen.add(group.name)
        items.push({
          kind: 'group',
          name: group.name,
          meta: group.now || group.type,
        })
      }
      for (const record of Object.values(view.records)) {
        if (!record || seen.has(record.name)) continue
        seen.add(record.name)
        const delay = record.history?.at(-1)?.delay
        items.push({
          kind: 'node',
          name: record.name,
          meta:
            typeof delay === 'number' && delay > 0 ? `${delay}ms` : record.type,
        })
      }
      setNodes(items)
    } catch (error) {
      console.error('Failed to load proxy nodes for overlay:', error)
    } finally {
      setLoadingNodes(false)
    }
  }, [])

  useEffect(() => {
    const label = getCurrentOverlayWindowLabel()
    labelRef.current = label
    let active = true

    const syncLatest = () => {
      void getAppProxyOverlayState(label)
        .then((latest) => {
          if (active && latest) {
            setState(latest)
          }
        })
        .catch(() => {})
    }

    syncLatest()
    const unlisten = subscribeAppProxyOverlayState((next) => {
      if (active) {
        setState(next)
      }
    })
    const pollTimer = window.setInterval(syncLatest, 1000)

    return () => {
      active = false
      window.clearInterval(pollTimer)
      unlisten()
    }
  }, [])

  useEffect(() => {
    if (!pickerOpen) return
    const timer = window.setTimeout(() => {
      searchInputRef.current?.focus()
    }, 60)
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === 'Escape') {
        closePicker()
      }
    }
    const onBlur = () => {
      closePicker()
    }
    window.addEventListener('keydown', onKeyDown)
    window.addEventListener('blur', onBlur)
    return () => {
      window.clearTimeout(timer)
      window.removeEventListener('keydown', onKeyDown)
      window.removeEventListener('blur', onBlur)
    }
  }, [pickerOpen, closePicker])

  const handleToggleMode = useCallback(async () => {
    if (!state || toggling) return
    if (pickerOpen) {
      closePicker()
    }
    setToggling(true)
    try {
      const nextMode = await toggleAppProxyRuleDirect(state.rule_id)
      setState((prev) => (prev ? { ...prev, mode: nextMode } : prev))
    } catch (error) {
      console.error('Failed to toggle App Proxy mode from overlay:', error)
    } finally {
      setToggling(false)
    }
  }, [state, toggling, pickerOpen, closePicker])

  const handleSelectTarget = useCallback(
    async (mode: AppProxyRuleMode, targetNode: string | null) => {
      if (!state || toggling) return
      closePicker()
      setToggling(true)
      try {
        await setAppProxyRuleTarget(state.rule_id, mode, targetNode)
        setState((prev) =>
          prev
            ? {
                ...prev,
                mode,
                target_node: mode === 'node' ? targetNode : null,
              }
            : prev,
        )
      } catch (error) {
        console.error('Failed to switch App Proxy target from overlay:', error)
      } finally {
        setToggling(false)
      }
    },
    [state, toggling, closePicker],
  )

  const filteredGroups = useMemo(() => {
    const q = search.trim().toLowerCase()
    return nodes.filter(
      (item) =>
        item.kind === 'group' &&
        (!q ||
          item.name.toLowerCase().includes(q) ||
          (item.meta?.toLowerCase().includes(q) ?? false)),
    )
  }, [nodes, search])

  const filteredNodes = useMemo(() => {
    const q = search.trim().toLowerCase()
    return nodes.filter(
      (item) =>
        item.kind === 'node' &&
        (!q ||
          item.name.toLowerCase().includes(q) ||
          (item.meta?.toLowerCase().includes(q) ?? false)),
    )
  }, [nodes, search])

  if (!state) {
    return <div className="hud-shell" />
  }

  const zh = isZhLocale(state.locale)
  const isDirect = state.mode === 'direct'
  const isBlock = state.mode === 'block'
  const modeClass = isDirect
    ? 'mode-direct'
    : isBlock
      ? 'mode-block'
      : 'mode-proxy'

  const [r, g, b] = parseHexRgb(state.background_color)
  const windowOpacity = Math.min(100, Math.max(20, state.opacity || 78)) / 100
  const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255
  const isLight = luminance >= 0.56
  const surfaceClass = isLight ? 'surface-light' : 'surface-dark'
  const capsuleBgAlpha = isLight ? 0.92 : 0.86
  const popoverBgAlpha = isLight ? 0.96 : 0.93
  const alignClass =
    state.align_h === 'start'
      ? 'align-start'
      : state.align_h === 'end'
        ? 'align-end'
        : 'align-center'
  const popClass = state.pop_direction === 'up' ? 'pop-up' : 'pop-down'
  const hasFlow = (state.up_bps ?? 0) > 0 || (state.down_bps ?? 0) > 0

  const routeLabel = isDirect
    ? zh
      ? '直连'
      : 'Direct'
    : isBlock
      ? zh
        ? '拦截'
        : 'Block'
      : state.mode === 'node' && state.target_node
        ? state.target_node
        : zh
          ? '规则'
          : 'Rules'

  const buttonLabel = isDirect
    ? zh
      ? '直连'
      : 'Direct'
    : isBlock
      ? zh
        ? '拦截'
        : 'Block'
      : zh
        ? '代理'
        : 'Proxy'

  const buttonTooltip = isDirect
    ? zh
      ? '当前直连 · 点击切换为代理模式'
      : 'Direct mode · Click to switch to Proxy'
    : zh
      ? '当前代理 · 点击切换为直连模式'
      : 'Proxy mode · Click to switch to Direct'

  const nodeTooltip = zh
    ? `${state.process_name} · 当前: ${routeLabel}\n点击快捷切换代理节点或策略组`
    : `${state.process_name} · Current: ${routeLabel}\nClick to switch proxy node or group`

  const trafficTooltip = zh
    ? `${state.process_name} · 活跃连接: ${state.active_connections}\n累计上行: ${formatBytes(state.total_sent)} / 累计下行: ${formatBytes(state.total_received)}`
    : `${state.process_name} · Connections: ${state.active_connections}\nTotal ↑ ${formatBytes(state.total_sent)} / ↓ ${formatBytes(state.total_received)}`

  return (
    <div
      className={`hud-shell ${surfaceClass} ${modeClass} ${alignClass} ${popClass}`}
    >
      <div
        className="hud-capsule"
        style={{
          backgroundColor: `rgba(${r}, ${g}, ${b}, ${capsuleBgAlpha})`,
          opacity: windowOpacity,
        }}
      >
        <button
          type="button"
          className={`hud-node-btn${pickerOpen ? ' open' : ''}`}
          title={nodeTooltip}
          onClick={() => {
            if (pickerOpen) {
              closePicker()
            } else {
              void openPicker()
            }
          }}
        >
          <span className={`hud-dot${hasFlow ? ' active-flow' : ''}`} />
          <span className="hud-route">{routeLabel}</span>
          <ChevronIcon rotated={pickerOpen} />
        </button>

        <span className="hud-divider" />

        <div className="hud-traffic" title={trafficTooltip}>
          <span className="hud-metric-inline">
            <span className="hud-rate-val">
              <span className="hud-arrow-up">↑</span>
              <span>{formatRate(state.up_bps)}</span>
            </span>
            <span className="hud-total-val">
              {formatBytes(state.total_sent)}
            </span>
          </span>
          <span className="hud-metric-sep" aria-hidden="true" />
          <span className="hud-metric-inline">
            <span className="hud-rate-val">
              <span className="hud-arrow-down">↓</span>
              <span>{formatRate(state.down_bps)}</span>
            </span>
            <span className="hud-total-val">
              {formatBytes(state.total_received)}
            </span>
          </span>
        </div>

        <span className="hud-divider" />

        <button
          type="button"
          className={`hud-toggle-btn ${isDirect ? 'is-direct' : isBlock ? 'is-block' : 'is-proxy'}`}
          disabled={toggling}
          title={buttonTooltip}
          onClick={() => void handleToggleMode()}
        >
          {toggling ? <span className="hud-spinner" /> : <SwapIcon />}
          <span>{buttonLabel}</span>
        </button>
      </div>

      {pickerOpen && (
        <div
          className="hud-popover"
          style={{
            backgroundColor: `rgba(${r}, ${g}, ${b}, ${popoverBgAlpha})`,
            opacity: Math.max(0.92, windowOpacity),
          }}
        >
          <div className="hud-search-row">
            <input
              ref={searchInputRef}
              type="text"
              className="hud-search-input"
              placeholder={
                zh ? '搜索策略组或节点...' : 'Search groups or nodes...'
              }
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
            <button
              type="button"
              className="hud-close-btn"
              onClick={closePicker}
              aria-label="Close"
            >
              ×
            </button>
          </div>

          <div className="hud-node-list">
            <button
              type="button"
              className={`hud-node-item${state.mode === 'rules' ? ' selected' : ''}`}
              onClick={() => void handleSelectTarget('rules', null)}
            >
              <span className="hud-node-item-name">
                {zh ? '遵循 Clash 规则' : 'Follow Clash Rules'}
              </span>
              <span className="hud-node-item-meta">
                {state.mode === 'rules' ? '✓' : 'Rules'}
              </span>
            </button>

            {loadingNodes ? (
              <div className="hud-empty">
                {zh ? '正在加载节点...' : 'Loading nodes...'}
              </div>
            ) : (
              <>
                {filteredGroups.length > 0 && (
                  <>
                    <div className="hud-section-label">
                      {zh ? '策略组' : 'Proxy Groups'}
                    </div>
                    {filteredGroups.map((group) => {
                      const active =
                        state.mode === 'node' &&
                        state.target_node === group.name
                      return (
                        <button
                          key={`group-${group.name}`}
                          type="button"
                          className={`hud-node-item${active ? ' selected' : ''}`}
                          onClick={() =>
                            void handleSelectTarget('node', group.name)
                          }
                        >
                          <span className="hud-node-item-name">
                            {group.name}
                          </span>
                          <span className="hud-node-item-meta">
                            {active ? '✓' : (group.meta ?? '')}
                          </span>
                        </button>
                      )
                    })}
                  </>
                )}

                {filteredNodes.length > 0 && (
                  <>
                    <div className="hud-section-label">
                      {zh ? '节点' : 'Nodes'}
                    </div>
                    {filteredNodes.map((node) => {
                      const active =
                        state.mode === 'node' && state.target_node === node.name
                      return (
                        <button
                          key={`node-${node.name}`}
                          type="button"
                          className={`hud-node-item${active ? ' selected' : ''}`}
                          onClick={() =>
                            void handleSelectTarget('node', node.name)
                          }
                        >
                          <span className="hud-node-item-name">
                            {node.name}
                          </span>
                          <span className="hud-node-item-meta">
                            {active ? '✓' : (node.meta ?? '')}
                          </span>
                        </button>
                      )
                    })}
                  </>
                )}

                {filteredGroups.length === 0 && filteredNodes.length === 0 && (
                  <div className="hud-empty">
                    {zh ? '未找到匹配节点' : 'No matching nodes'}
                  </div>
                )}
              </>
            )}
          </div>
        </div>
      )}
    </div>
  )
}
