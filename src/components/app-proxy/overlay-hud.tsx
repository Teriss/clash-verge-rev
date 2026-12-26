import { useCallback, useEffect, useState } from 'react'

import {
  getCurrentOverlayWindowLabel,
  subscribeAppProxyOverlayState,
} from '@/services/bus/app-proxy-overlay'
import {
  type AppProxyOverlayStateView,
  getAppProxyOverlayState,
  toggleAppProxyRuleDirect,
} from '@/services/cmds'

const formatRate = (bps?: number | null): string => {
  if (typeof bps !== 'number' || !Number.isFinite(bps) || bps <= 0) {
    return '0 B/s'
  }
  const units = ['B/s', 'K/s', 'M/s', 'G/s']
  let val = bps
  let idx = 0
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024
    idx += 1
  }
  const fixed = val >= 100 || idx === 0 ? Math.round(val) : val.toFixed(1)
  return `${fixed} ${units[idx]}`
}

const formatBytes = (bytes?: number | null): string => {
  if (typeof bytes !== 'number' || !Number.isFinite(bytes) || bytes <= 0) {
    return '0 B'
  }
  const units = ['B', 'KB', 'MB', 'GB']
  let val = bytes
  let idx = 0
  while (val >= 1024 && idx < units.length - 1) {
    val /= 1024
    idx += 1
  }
  const fixed = val >= 100 || idx === 0 ? Math.round(val) : val.toFixed(1)
  return `${fixed} ${units[idx]}`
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

export const AppProxyOverlayHud = () => {
  const [state, setState] = useState<AppProxyOverlayStateView | null>(null)
  const [toggling, setToggling] = useState(false)

  useEffect(() => {
    const label = getCurrentOverlayWindowLabel()
    let active = true

    void getAppProxyOverlayState(label)
      .then((initial) => {
        if (active && initial) {
          setState(initial)
        }
      })
      .catch(() => {})

    const unlisten = subscribeAppProxyOverlayState((next) => {
      if (active) {
        setState(next)
      }
    })

    return () => {
      active = false
      unlisten()
    }
  }, [])

  const handleToggleMode = useCallback(async () => {
    if (!state || toggling) return
    setToggling(true)
    try {
      const nextMode = await toggleAppProxyRuleDirect(state.rule_id)
      setState((prev) => (prev ? { ...prev, mode: nextMode } : prev))
    } catch (error) {
      console.error('Failed to toggle App Proxy mode from overlay:', error)
    } finally {
      setToggling(false)
    }
  }, [state, toggling])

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
  const alpha = Math.min(96, Math.max(35, state.opacity || 78)) / 100
  const luminance = (0.299 * r + 0.587 * g + 0.114 * b) / 255
  const surfaceClass = luminance >= 0.56 ? 'surface-light' : 'surface-dark'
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

  const summaryTooltip = zh
    ? `${state.process_name} · ${routeLabel}\n连接数: ${state.active_connections}\n累计上行: ${formatBytes(state.total_sent)} / 下行: ${formatBytes(state.total_received)}`
    : `${state.process_name} · ${routeLabel}\nConnections: ${state.active_connections}\nTotal ↑ ${formatBytes(state.total_sent)} / ↓ ${formatBytes(state.total_received)}`

  return (
    <div className={`hud-shell ${surfaceClass} ${modeClass}`}>
      <div
        className="hud-capsule"
        title={summaryTooltip}
        style={{ backgroundColor: `rgba(${r}, ${g}, ${b}, ${alpha})` }}
      >
        <span className={`hud-dot${hasFlow ? ' active-flow' : ''}`} />
        <span className="hud-route">{routeLabel}</span>
        <div className="hud-speeds">
          <span className="hud-speed-item">
            <span className="hud-arrow-up">↑</span>
            <span>{formatRate(state.up_bps)}</span>
          </span>
          <span className="hud-speed-item">
            <span className="hud-arrow-down">↓</span>
            <span>{formatRate(state.down_bps)}</span>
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
    </div>
  )
}
