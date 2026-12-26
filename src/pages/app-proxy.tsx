import AddRoundedIcon from '@mui/icons-material/AddRounded'
import AppsRoundedIcon from '@mui/icons-material/AppsRounded'
import ArrowDownwardRoundedIcon from '@mui/icons-material/ArrowDownwardRounded'
import ArrowUpwardRoundedIcon from '@mui/icons-material/ArrowUpwardRounded'
import BuildRoundedIcon from '@mui/icons-material/BuildRounded'
import DeleteOutlineRoundedIcon from '@mui/icons-material/DeleteOutlineRounded'
import EditOutlinedIcon from '@mui/icons-material/EditOutlined'
import FolderOpenOutlinedIcon from '@mui/icons-material/FolderOpenOutlined'
import PictureInPictureAltRoundedIcon from '@mui/icons-material/PictureInPictureAltRounded'
import RefreshRoundedIcon from '@mui/icons-material/RefreshRounded'
import WarningAmberRoundedIcon from '@mui/icons-material/WarningAmberRounded'
import {
  Alert,
  Autocomplete,
  Box,
  Button,
  Card,
  CardContent,
  Checkbox,
  Chip,
  Collapse,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  Divider,
  FormControl,
  FormControlLabel,
  IconButton,
  InputLabel,
  List,
  ListItem,
  ListItemButton,
  ListItemText,
  MenuItem,
  Select,
  Slider,
  Stack,
  Switch,
  Tab,
  Table,
  TableBody,
  TableCell,
  TableContainer,
  TableHead,
  TableRow,
  Tabs,
  TextField,
  ToggleButton,
  ToggleButtonGroup,
  Tooltip,
  Typography,
} from '@mui/material'
import { open as openFileDialog } from '@tauri-apps/plugin-dialog'
import { nanoid } from 'nanoid'
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { useTranslation } from 'react-i18next'

import { BasePage } from '@/components/base'
import { useVerge } from '@/hooks/use-verge'
import { useVisibility } from '@/hooks/use-visibility'
import { useProxiesData } from '@/providers/app-data-context'
import {
  type AppProxyFlowView,
  type AppProxyNodeBinding,
  type AppProxyOverlayPosition,
  type AppProxyOverlaySettings,
  type AppProxyOverlayVisibility,
  type AppProxyProtocol,
  type AppProxyRule,
  type AppProxyRuleMode,
  type AppProxySettings,
  type AppProxyStatusView,
  type RunningProcessInfo,
  getAppProxyFlows,
  getAppProxyStatus,
  listRunningProcesses,
  previewAppProxyOverlayStyle,
  reinstallService,
} from '@/services/cmds'
import { showNotice } from '@/services/notice-service'
import parseTraffic from '@/utils/parse-traffic'

const DEFAULT_BASE_PORT = 17890
const DEFAULT_RELAY_TCP_PORT = 34020
const DEFAULT_RELAY_UDP_PORT = 34021
const DEFAULT_OVERLAY_BG_COLOR = '#ffffff'
const DEFAULT_OVERLAY_OPACITY = 78

const OVERLAY_COLOR_PRESETS = [
  { color: '#ffffff', label: 'White' },
  { color: '#f1f5f9', label: 'Frost' },
  { color: '#e0f2fe', label: 'Sky' },
  { color: '#dcfce7', label: 'Mint' },
  { color: '#181c28', label: 'Dark' },
] as const

const DEFAULT_OVERLAY_SETTINGS: AppProxyOverlaySettings = {
  enabled: false,
  position: 'bottom-right',
  visibility: 'active-only',
  background_color: DEFAULT_OVERLAY_BG_COLOR,
  opacity: DEFAULT_OVERLAY_OPACITY,
}

type OverlayGridCell =
  | { kind: 'position'; value: AppProxyOverlayPosition; labelKey: string }
  | { kind: 'center' }

const OVERLAY_GRID_CELLS: readonly OverlayGridCell[] = [
  {
    kind: 'position',
    value: 'top-left',
    labelKey: 'app_proxy.page.overlay.positions.topLeft',
  },
  {
    kind: 'position',
    value: 'top-center',
    labelKey: 'app_proxy.page.overlay.positions.topCenter',
  },
  {
    kind: 'position',
    value: 'top-right',
    labelKey: 'app_proxy.page.overlay.positions.topRight',
  },
  {
    kind: 'position',
    value: 'middle-left',
    labelKey: 'app_proxy.page.overlay.positions.middleLeft',
  },
  { kind: 'center' },
  {
    kind: 'position',
    value: 'middle-right',
    labelKey: 'app_proxy.page.overlay.positions.middleRight',
  },
  {
    kind: 'position',
    value: 'bottom-left',
    labelKey: 'app_proxy.page.overlay.positions.bottomLeft',
  },
  {
    kind: 'position',
    value: 'bottom-center',
    labelKey: 'app_proxy.page.overlay.positions.bottomCenter',
  },
  {
    kind: 'position',
    value: 'bottom-right',
    labelKey: 'app_proxy.page.overlay.positions.bottomRight',
  },
]

interface NodeOption {
  name: string
  category: 'group' | 'node' | 'builtin'
  subtitle?: string
}

const normalizeSettings = (
  raw?: Partial<AppProxySettings> | null,
): AppProxySettings => ({
  enabled: raw?.enabled ?? false,
  listener_base_port: raw?.listener_base_port ?? DEFAULT_BASE_PORT,
  relay_tcp_port: raw?.relay_tcp_port ?? DEFAULT_RELAY_TCP_PORT,
  relay_udp_port: raw?.relay_udp_port ?? DEFAULT_RELAY_UDP_PORT,
  send_domain_to_proxy: raw?.send_domain_to_proxy ?? true,
  overlay: {
    enabled: raw?.overlay?.enabled ?? DEFAULT_OVERLAY_SETTINGS.enabled,
    position: raw?.overlay?.position ?? DEFAULT_OVERLAY_SETTINGS.position,
    visibility: raw?.overlay?.visibility ?? DEFAULT_OVERLAY_SETTINGS.visibility,
    background_color:
      raw?.overlay?.background_color || DEFAULT_OVERLAY_BG_COLOR,
    opacity: raw?.overlay?.opacity ?? DEFAULT_OVERLAY_OPACITY,
  },
  rules: (raw?.rules ?? []).map((rule) => ({
    id: rule.id || nanoid(8),
    process_name: rule.process_name ?? '',
    enabled: rule.enabled ?? true,
    mode: rule.mode ?? 'rules',
    target_node: rule.target_node ?? undefined,
    last_proxy_mode: rule.last_proxy_mode ?? undefined,
    show_overlay: rule.show_overlay ?? true,
    protocol: rule.protocol ?? 'both',
    target_hosts: rule.target_hosts ?? undefined,
    target_ports: rule.target_ports ?? undefined,
    target_domains: rule.target_domains ?? undefined,
    localhost_via_proxy: rule.localhost_via_proxy ?? false,
    note: rule.note ?? undefined,
  })),
})

const createEmptyRule = (processName = ''): AppProxyRule => ({
  id: nanoid(8),
  process_name: processName,
  enabled: true,
  mode: 'rules',
  target_node: undefined,
  last_proxy_mode: undefined,
  show_overlay: true,
  protocol: 'both',
  target_hosts: undefined,
  target_ports: undefined,
  target_domains: undefined,
  localhost_via_proxy: false,
  note: undefined,
})

const formatBytes = (value?: number | null) => {
  const [num, unit] = parseTraffic(value ?? 0)
  return `${num} ${unit}`
}

const formatAge = (ageMs: number) => {
  if (ageMs === 0xffffffff) return '-'
  const secs = Math.floor(ageMs / 1000)
  if (secs < 60) return `${secs}s`
  const mins = Math.floor(secs / 60)
  if (mins < 60) return `${mins}m ${secs % 60}s`
  const hours = Math.floor(mins / 60)
  return `${hours}h ${mins % 60}m`
}

const extractFileName = (filePath: string) => {
  const parts = filePath.split(/[/\\]/)
  return parts[parts.length - 1] ?? filePath
}

const AppProxyPage = () => {
  const { t } = useTranslation()
  const { verge, patchVerge } = useVerge()
  const { proxyView } = useProxiesData(true)
  const pageVisible = useVisibility()

  const baseSettings = useMemo(
    () => normalizeSettings(verge?.app_proxy),
    [verge?.app_proxy],
  )
  const [optimisticSettings, setOptimisticSettings] =
    useState<AppProxySettings | null>(null)
  const settings = optimisticSettings ?? baseSettings

  const [activeTab, setActiveTab] = useState<'rules' | 'flows'>('rules')
  const [status, setStatus] = useState<AppProxyStatusView | null>(null)
  const [flows, setFlows] = useState<AppProxyFlowView[]>([])
  const [reinstalling, setReinstalling] = useState(false)
  const [colorDraft, setColorDraft] = useState<string | null>(null)
  const [opacityDraft, setOpacityDraft] = useState<number | null>(null)
  const previewRafRef = useRef<number | null>(null)
  const pendingPreviewRef = useRef<{ color: string; opacity: number } | null>(
    null,
  )
  const colorCommitTimerRef = useRef<number | null>(null)
  const [basePortDraft, setBasePortDraft] = useState<string | null>(null)
  const [relayTcpPortDraft, setRelayTcpPortDraft] = useState<string | null>(
    null,
  )
  const [relayUdpPortDraft, setRelayUdpPortDraft] = useState<string | null>(
    null,
  )
  const basePortInput = basePortDraft ?? String(settings.listener_base_port)
  const relayTcpPortInput = relayTcpPortDraft ?? String(settings.relay_tcp_port)
  const relayUdpPortInput = relayUdpPortDraft ?? String(settings.relay_udp_port)
  const colorValue = colorDraft ?? settings.overlay.background_color
  const opacityValue = opacityDraft ?? settings.overlay.opacity

  const scheduleOverlayStylePreview = useCallback(
    (color: string, opacity: number) => {
      pendingPreviewRef.current = { color, opacity }
      if (previewRafRef.current !== null) return
      previewRafRef.current = window.requestAnimationFrame(() => {
        previewRafRef.current = null
        const latest = pendingPreviewRef.current
        if (!latest) return
        void previewAppProxyOverlayStyle(latest.color, latest.opacity).catch(
          () => {},
        )
      })
    },
    [],
  )

  useEffect(() => {
    return () => {
      if (previewRafRef.current !== null) {
        window.cancelAnimationFrame(previewRafRef.current)
      }
      if (colorCommitTimerRef.current !== null) {
        window.clearTimeout(colorCommitTimerRef.current)
      }
    }
  }, [])

  const [ruleDialogOpen, setRuleDialogOpen] = useState(false)
  const [editingRuleId, setEditingRuleId] = useState<string | null>(null)
  const [draftRule, setDraftRule] = useState<AppProxyRule>(() =>
    createEmptyRule(),
  )
  const [showAdvanced, setShowAdvanced] = useState(false)

  const [pickerOpen, setPickerOpen] = useState(false)
  const [pickerLoading, setPickerLoading] = useState(false)
  const [processes, setProcesses] = useState<RunningProcessInfo[]>([])
  const [processSearch, setProcessSearch] = useState('')
  const [pickerTarget, setPickerTarget] = useState<'new-rule' | 'dialog'>(
    'new-rule',
  )

  const refreshStatus = useCallback(async () => {
    try {
      const next = await getAppProxyStatus()
      setStatus(next)
    } catch (error) {
      console.error('Failed to query App Proxy status:', error)
    }
  }, [])

  const refreshFlows = useCallback(async () => {
    try {
      const next = await getAppProxyFlows()
      setFlows(next)
    } catch (error) {
      console.error('Failed to query App Proxy flows:', error)
    }
  }, [])

  useEffect(() => {
    if (!pageVisible) return
    void refreshStatus()
  }, [pageVisible, refreshStatus])

  useEffect(() => {
    if (!pageVisible || activeTab !== 'flows') return
    void refreshFlows()
    const timer = window.setInterval(() => {
      void refreshFlows()
    }, 1500)
    return () => window.clearInterval(timer)
  }, [pageVisible, activeTab, refreshFlows])

  const nodeOptions = useMemo<NodeOption[]>(() => {
    const options: NodeOption[] = []
    const seen = new Set<string>()

    if (proxyView) {
      for (const group of proxyView.groups) {
        if (seen.has(group.name)) continue
        seen.add(group.name)
        options.push({
          name: group.name,
          category: 'group',
          subtitle: group.now ? `${group.type} · ${group.now}` : group.type,
        })
      }
      for (const record of Object.values(proxyView.records)) {
        if (!record || seen.has(record.name)) continue
        seen.add(record.name)
        const lastDelay = record.history?.at(-1)?.delay
        const delayText =
          typeof lastDelay === 'number' && lastDelay > 0
            ? `${lastDelay}ms`
            : undefined
        options.push({
          name: record.name,
          category: 'node',
          subtitle: delayText ? `${record.type} · ${delayText}` : record.type,
        })
      }
    }

    for (const builtin of ['DIRECT', 'REJECT']) {
      if (!seen.has(builtin)) {
        options.push({ name: builtin, category: 'builtin' })
      }
    }

    return options
  }, [proxyView])

  const bindingByNode = useMemo(() => {
    const map = new Map<string, AppProxyNodeBinding>()
    for (const binding of status?.bindings ?? []) {
      map.set(binding.node, binding)
    }
    return map
  }, [status?.bindings])

  const saveSettings = useCallback(
    async (
      next: AppProxySettings,
      options: { notify?: boolean; refreshServiceStatus?: boolean } = {},
    ) => {
      const { notify = false, refreshServiceStatus = true } = options
      setOptimisticSettings(next)
      try {
        await patchVerge({ app_proxy: next })
        if (refreshServiceStatus) {
          await refreshStatus()
        }
        if (notify) {
          showNotice.success(t('app_proxy.page.feedback.saved'))
        }
      } catch (error) {
        showNotice.error(error)
        if (refreshServiceStatus) {
          await refreshStatus()
        }
      } finally {
        setOptimisticSettings(null)
      }
    },
    [patchVerge, refreshStatus, t],
  )

  const handleToggleMaster = async (enabled: boolean) => {
    await saveSettings(
      { ...settings, enabled },
      { notify: false, refreshServiceStatus: true },
    )
  }

  const handleToggleSendDomain = async (sendDomain: boolean) => {
    await saveSettings(
      { ...settings, send_domain_to_proxy: sendDomain },
      { notify: false, refreshServiceStatus: true },
    )
  }

  const handleUpdateOverlay = async (
    patch: Partial<AppProxyOverlaySettings>,
  ) => {
    await saveSettings(
      {
        ...settings,
        overlay: { ...settings.overlay, ...patch },
      },
      { notify: false, refreshServiceStatus: false },
    )
  }

  const handleToggleRuleOverlay = async (
    ruleId: string,
    showOverlay: boolean,
  ) => {
    const nextRules = settings.rules.map((r) =>
      r.id === ruleId ? { ...r, show_overlay: showOverlay } : r,
    )
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: false, refreshServiceStatus: false },
    )
  }

  const handleSetAllRulesOverlay = async (showOverlay: boolean) => {
    const nextRules = settings.rules.map((r) => ({
      ...r,
      show_overlay: showOverlay,
    }))
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: false, refreshServiceStatus: false },
    )
  }

  const handleSavePorts = async () => {
    const parsedBase = Number.parseInt(basePortInput, 10)
    const parsedTcp = Number.parseInt(relayTcpPortInput, 10)
    const parsedUdp = Number.parseInt(relayUdpPortInput, 10)

    if (
      Number.isNaN(parsedBase) ||
      parsedBase < 1024 ||
      parsedBase > 65000 ||
      Number.isNaN(parsedTcp) ||
      parsedTcp < 1024 ||
      parsedTcp > 65535 ||
      Number.isNaN(parsedUdp) ||
      parsedUdp < 1024 ||
      parsedUdp > 65535 ||
      parsedTcp === parsedUdp
    ) {
      showNotice.error(t('app_proxy.page.feedback.invalidRelayPorts'))
      setBasePortDraft(null)
      setRelayTcpPortDraft(null)
      setRelayUdpPortDraft(null)
      return
    }

    if (
      parsedBase === settings.listener_base_port &&
      parsedTcp === settings.relay_tcp_port &&
      parsedUdp === settings.relay_udp_port
    ) {
      setBasePortDraft(null)
      setRelayTcpPortDraft(null)
      setRelayUdpPortDraft(null)
      return
    }

    await saveSettings(
      {
        ...settings,
        listener_base_port: parsedBase,
        relay_tcp_port: parsedTcp,
        relay_udp_port: parsedUdp,
      },
      { notify: true, refreshServiceStatus: true },
    )
    setBasePortDraft(null)
    setRelayTcpPortDraft(null)
    setRelayUdpPortDraft(null)
  }

  const handleReinstallService = async () => {
    setReinstalling(true)
    try {
      await reinstallService()
      showNotice.success(t('app_proxy.page.feedback.serviceInstalled'))
      await refreshStatus()
    } catch (error) {
      showNotice.error(error)
    } finally {
      setReinstalling(false)
    }
  }

  const openAddRuleDialog = (processName = '') => {
    setEditingRuleId(null)
    setDraftRule(createEmptyRule(processName))
    setShowAdvanced(false)
    setRuleDialogOpen(true)
  }

  const openEditRuleDialog = (rule: AppProxyRule) => {
    setEditingRuleId(rule.id)
    setDraftRule({ ...rule })
    setShowAdvanced(
      Boolean(
        rule.target_hosts ||
          rule.target_ports ||
          rule.target_domains ||
          rule.localhost_via_proxy ||
          rule.note,
      ),
    )
    setRuleDialogOpen(true)
  }

  const handleBrowseExe = async () => {
    try {
      const selected = await openFileDialog({
        multiple: false,
        filters: [{ name: 'Executable', extensions: ['exe'] }],
      })
      if (typeof selected === 'string' && selected.trim()) {
        setDraftRule((prev) => ({
          ...prev,
          process_name: extractFileName(selected),
        }))
      }
    } catch (error) {
      showNotice.error(error)
    }
  }

  const openProcessPicker = async (target: 'new-rule' | 'dialog') => {
    setPickerTarget(target)
    setProcessSearch('')
    setPickerOpen(true)
    setPickerLoading(true)
    try {
      const list = await listRunningProcesses()
      setProcesses(list)
    } catch (error) {
      showNotice.error(error)
    } finally {
      setPickerLoading(false)
    }
  }

  const handlePickProcess = (proc: RunningProcessInfo) => {
    setPickerOpen(false)
    if (pickerTarget === 'dialog') {
      setDraftRule((prev) => ({ ...prev, process_name: proc.name }))
    } else {
      openAddRuleDialog(proc.name)
    }
  }

  const handleSaveRuleDialog = async () => {
    const processName = draftRule.process_name.trim()
    if (!processName) {
      showNotice.error(t('app_proxy.page.feedback.processRequired'))
      return
    }
    const targetNode = draftRule.target_node?.trim() || undefined
    if (draftRule.mode === 'node' && !targetNode) {
      showNotice.error(t('app_proxy.page.feedback.nodeRequired'))
      return
    }

    const cleaned: AppProxyRule = {
      ...draftRule,
      process_name: processName,
      target_node: draftRule.mode === 'node' ? targetNode : undefined,
      target_hosts: draftRule.target_hosts?.trim() || undefined,
      target_ports: draftRule.target_ports?.trim() || undefined,
      target_domains: draftRule.target_domains?.trim() || undefined,
      note: draftRule.note?.trim() || undefined,
    }

    const nextRules = editingRuleId
      ? settings.rules.map((r) => (r.id === editingRuleId ? cleaned : r))
      : [...settings.rules, cleaned]

    setRuleDialogOpen(false)
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: true, refreshServiceStatus: true },
    )
  }

  const handleToggleRuleEnabled = async (ruleId: string, enabled: boolean) => {
    const nextRules = settings.rules.map((r) =>
      r.id === ruleId ? { ...r, enabled } : r,
    )
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: false, refreshServiceStatus: true },
    )
  }

  const handleQuickChangeNode = async (ruleId: string, nodeName: string) => {
    const trimmed = nodeName.trim()
    if (!trimmed) return
    const nextRules = settings.rules.map((r) =>
      r.id === ruleId
        ? { ...r, mode: 'node' as AppProxyRuleMode, target_node: trimmed }
        : r,
    )
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: false, refreshServiceStatus: true },
    )
  }

  const handleDeleteRule = async (ruleId: string) => {
    const nextRules = settings.rules.filter((r) => r.id !== ruleId)
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: true, refreshServiceStatus: true },
    )
  }

  const handleMoveRule = async (index: number, delta: -1 | 1) => {
    const targetIndex = index + delta
    if (targetIndex < 0 || targetIndex >= settings.rules.length) return
    const nextRules = [...settings.rules]
    const [moved] = nextRules.splice(index, 1)
    nextRules.splice(targetIndex, 0, moved)
    await saveSettings(
      { ...settings, rules: nextRules },
      { notify: false, refreshServiceStatus: true },
    )
  }

  const filteredProcesses = useMemo(() => {
    const query = processSearch.trim().toLowerCase()
    if (!query) return processes
    return processes.filter(
      (proc) =>
        proc.name.toLowerCase().includes(query) ||
        (proc.path?.toLowerCase().includes(query) ?? false),
    )
  }, [processes, processSearch])

  const statusAlert = useMemo(() => {
    if (!status) return null
    if (!status.supported_platform) {
      return {
        severity: 'warning' as const,
        text: t('app_proxy.page.status.unsupportedPlatform'),
        showReinstall: false,
      }
    }
    if (!status.service_running) {
      return {
        severity: 'warning' as const,
        text: t('app_proxy.page.status.serviceRequired'),
        showReinstall: true,
      }
    }
    if (!status.service_supports_app_proxy) {
      return {
        severity: 'warning' as const,
        text: t('app_proxy.page.status.serviceUpgradeRequired'),
        showReinstall: true,
      }
    }
    if (!status.dll_available) {
      return {
        severity: 'error' as const,
        text: t('app_proxy.page.status.dllMissing'),
        showReinstall: true,
      }
    }
    if (status.last_error) {
      return {
        severity: 'error' as const,
        text: status.last_error,
        showReinstall: false,
      }
    }
    return null
  }, [status, t])

  const getOptionGroupLabel = (category: NodeOption['category']) => {
    if (category === 'group') return t('app_proxy.page.dialog.groupSection')
    if (category === 'node') return t('app_proxy.page.dialog.nodeSection')
    return t('app_proxy.page.dialog.builtinSection')
  }

  const getProtocolLabel = (protocol: AppProxyProtocol) => {
    if (protocol === 'tcp') return t('app_proxy.page.protocols.tcp')
    if (protocol === 'udp') return t('app_proxy.page.protocols.udp')
    return t('app_proxy.page.protocols.both')
  }

  const renderModeChip = (rule: AppProxyRule) => {
    if (rule.mode === 'rules') {
      return (
        <Chip
          size="small"
          color="primary"
          variant="outlined"
          label={t('app_proxy.page.modes.rules')}
        />
      )
    }
    if (rule.mode === 'direct') {
      return (
        <Chip
          size="small"
          color="success"
          variant="outlined"
          label={t('app_proxy.page.modes.direct')}
        />
      )
    }
    if (rule.mode === 'block') {
      return (
        <Chip
          size="small"
          color="error"
          variant="outlined"
          label={t('app_proxy.page.modes.block')}
        />
      )
    }
    const binding = rule.target_node
      ? bindingByNode.get(rule.target_node)
      : undefined
    return (
      <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
        <Autocomplete
          size="small"
          freeSolo
          disableClearable
          sx={{ minWidth: 210 }}
          options={nodeOptions}
          groupBy={(option) =>
            typeof option === 'string'
              ? t('app_proxy.page.dialog.nodeSection')
              : getOptionGroupLabel(option.category)
          }
          getOptionLabel={(option) =>
            typeof option === 'string' ? option : option.name
          }
          value={rule.target_node ?? ''}
          onChange={(_, value) => {
            const name = typeof value === 'string' ? value : value?.name
            if (name && name !== rule.target_node) {
              void handleQuickChangeNode(rule.id, name)
            }
          }}
          renderOption={(props, option) => {
            const { key: _optionKey, ...optionProps } = props
            return (
              <li key={`${option.category}-${option.name}`} {...optionProps}>
                <Box>
                  <Typography variant="body2">{option.name}</Typography>
                  {option.subtitle && (
                    <Typography variant="caption" color="text.secondary">
                      {option.subtitle}
                    </Typography>
                  )}
                </Box>
              </li>
            )
          }}
          renderInput={(params) => (
            <TextField
              {...params}
              size="small"
              placeholder={t('app_proxy.page.dialog.targetNodePlaceholder')}
            />
          )}
        />
        {binding?.fallback_to_rules && (
          <Tooltip title={t('app_proxy.page.table.fallbackWarning')}>
            <WarningAmberRoundedIcon fontSize="small" color="warning" />
          </Tooltip>
        )}
      </Stack>
    )
  }

  const renderPortBadge = (rule: AppProxyRule) => {
    if (rule.mode === 'direct' || rule.mode === 'block') {
      return (
        <Typography variant="caption" color="text.secondary">
          -
        </Typography>
      )
    }
    if (rule.mode === 'node' && rule.target_node) {
      const binding = bindingByNode.get(rule.target_node)
      if (binding) {
        return (
          <Chip
            size="small"
            color={binding.fallback_to_rules ? 'warning' : 'secondary'}
            variant="outlined"
            label={t('app_proxy.page.table.pinnedPortLabel', {
              port: binding.port,
            })}
          />
        )
      }
    }
    return (
      <Chip
        size="small"
        variant="outlined"
        label={t('app_proxy.page.table.defaultPortLabel', {
          port: status?.mixed_port ?? 7897,
        })}
      />
    )
  }

  const renderFiltersSummary = (rule: AppProxyRule) => {
    const parts: string[] = []
    if (rule.target_domains) parts.push(`DOM: ${rule.target_domains}`)
    if (rule.target_hosts) parts.push(`IP: ${rule.target_hosts}`)
    if (rule.target_ports) parts.push(`PORT: ${rule.target_ports}`)
    if (rule.localhost_via_proxy) parts.push('localhost')
    if (parts.length === 0) {
      return (
        <Typography variant="caption" color="text.secondary">
          {t('app_proxy.page.table.allTraffic')}
        </Typography>
      )
    }
    return (
      <Typography
        variant="caption"
        color="text.secondary"
        sx={{ display: 'block', maxWidth: 200 }}
        noWrap
        title={parts.join(' | ')}
      >
        {parts.join(' | ')}
      </Typography>
    )
  }

  return (
    <BasePage
      title={t('app_proxy.page.title')}
      header={
        <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
          <Button
            size="small"
            variant="outlined"
            startIcon={<AppsRoundedIcon />}
            onClick={() => void openProcessPicker('new-rule')}
          >
            {t('app_proxy.page.actions.pickProcess')}
          </Button>
          <Button
            size="small"
            variant="contained"
            startIcon={<AddRoundedIcon />}
            onClick={() => openAddRuleDialog()}
          >
            {t('app_proxy.page.actions.addRule')}
          </Button>
        </Stack>
      }
    >
      <Box sx={{ pb: 2, display: 'flex', flexDirection: 'column', gap: 2 }}>
        <Card variant="outlined">
          <CardContent
            sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}
          >
            <Stack
              direction="row"
              spacing={1.5}
              sx={{
                justifyContent: 'space-between',
                alignItems: 'center',
              }}
            >
              <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
                  {t('app_proxy.page.status.masterSwitch')}
                </Typography>
                <Chip
                  size="small"
                  color={status?.running ? 'success' : 'default'}
                  label={
                    status?.running
                      ? t('app_proxy.page.status.running')
                      : t('app_proxy.page.status.stopped')
                  }
                />
              </Stack>

              <Switch
                checked={settings.enabled}
                onChange={(_, checked) => void handleToggleMaster(checked)}
              />
            </Stack>

            {statusAlert && (
              <Alert
                severity={statusAlert.severity}
                action={
                  statusAlert.showReinstall ? (
                    <Button
                      size="small"
                      color="inherit"
                      startIcon={<BuildRoundedIcon />}
                      disabled={reinstalling}
                      onClick={() => void handleReinstallService()}
                    >
                      {t('app_proxy.page.status.reinstallService')}
                    </Button>
                  ) : undefined
                }
              >
                {statusAlert.text}
              </Alert>
            )}

            <Divider />

            <Stack
              direction={{ xs: 'column', md: 'row' }}
              spacing={2}
              sx={{
                alignItems: { xs: 'flex-start', md: 'center' },
                justifyContent: 'space-between',
              }}
            >
              <Stack
                direction="row"
                spacing={1}
                useFlexGap
                sx={{ flexWrap: 'wrap' }}
              >
                <Chip
                  size="small"
                  variant="outlined"
                  label={`${t('app_proxy.page.status.mixedPort')}: ${status?.mixed_port ?? 7897}`}
                />
                <Chip
                  size="small"
                  variant="outlined"
                  label={`${t('app_proxy.page.status.relayPort')}: ${status?.relay_tcp_port ?? settings.relay_tcp_port} / ${status?.relay_udp_port ?? settings.relay_udp_port}`}
                />
                <Chip
                  size="small"
                  variant="outlined"
                  label={`${t('app_proxy.page.status.activeRules')}: ${status?.active_rules ?? 0}`}
                />
                <Chip
                  size="small"
                  variant="outlined"
                  label={`${t('app_proxy.page.status.pinnedPorts')}: ${status?.bindings.length ?? 0}`}
                />
              </Stack>

              <Stack
                direction={{ xs: 'column', sm: 'row' }}
                spacing={2}
                sx={{ alignItems: { xs: 'flex-start', sm: 'center' } }}
              >
                <Tooltip title={t('app_proxy.page.status.sendDomainDesc')}>
                  <FormControlLabel
                    control={
                      <Switch
                        size="small"
                        checked={settings.send_domain_to_proxy}
                        onChange={(_, checked) =>
                          void handleToggleSendDomain(checked)
                        }
                      />
                    }
                    label={
                      <Typography variant="body2">
                        {t('app_proxy.page.status.sendDomain')}
                      </Typography>
                    }
                  />
                </Tooltip>

                <Stack
                  direction="row"
                  spacing={1}
                  useFlexGap
                  sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                >
                  <Tooltip title={t('app_proxy.page.status.relayPortHint')}>
                    <TextField
                      size="small"
                      type="number"
                      label={t('app_proxy.page.status.relayTcpPort')}
                      value={relayTcpPortInput}
                      onChange={(e) => setRelayTcpPortDraft(e.target.value)}
                      sx={{ width: 128 }}
                    />
                  </Tooltip>
                  <Tooltip title={t('app_proxy.page.status.relayPortHint')}>
                    <TextField
                      size="small"
                      type="number"
                      label={t('app_proxy.page.status.relayUdpPort')}
                      value={relayUdpPortInput}
                      onChange={(e) => setRelayUdpPortDraft(e.target.value)}
                      sx={{ width: 128 }}
                    />
                  </Tooltip>
                  <TextField
                    size="small"
                    type="number"
                    label={t('app_proxy.page.status.basePort')}
                    value={basePortInput}
                    onChange={(e) => setBasePortDraft(e.target.value)}
                    sx={{ width: 144 }}
                  />
                  <Button
                    size="small"
                    variant="outlined"
                    disabled={
                      basePortInput === String(settings.listener_base_port) &&
                      relayTcpPortInput === String(settings.relay_tcp_port) &&
                      relayUdpPortInput === String(settings.relay_udp_port)
                    }
                    onClick={() => void handleSavePorts()}
                  >
                    {t('app_proxy.page.status.saveSettings')}
                  </Button>
                </Stack>
              </Stack>
            </Stack>
          </CardContent>
        </Card>

        <Card variant="outlined">
          <CardContent
            sx={{ display: 'flex', flexDirection: 'column', gap: 2 }}
          >
            <Stack
              direction="row"
              spacing={1.5}
              sx={{
                justifyContent: 'space-between',
                alignItems: 'center',
              }}
            >
              <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
                <PictureInPictureAltRoundedIcon color="primary" />
                <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
                  {t('app_proxy.page.overlay.title')}
                </Typography>
              </Stack>

              <Switch
                checked={settings.overlay.enabled}
                onChange={(_, checked) =>
                  void handleUpdateOverlay({ enabled: checked })
                }
              />
            </Stack>

            <Collapse in={settings.overlay.enabled}>
              <Divider sx={{ mb: 2 }} />
              <Stack
                direction={{ xs: 'column', md: 'row' }}
                spacing={3}
                sx={{ justifyContent: 'space-between' }}
              >
                <Stack spacing={2} sx={{ flex: 1, minWidth: 0 }}>
                  <Stack
                    direction={{ xs: 'column', sm: 'row' }}
                    spacing={2.5}
                    sx={{ alignItems: { xs: 'flex-start', sm: 'center' } }}
                  >
                    <Box>
                      <Typography
                        variant="body2"
                        sx={{ fontWeight: 600, mb: 1 }}
                      >
                        {t('app_proxy.page.overlay.visibilityLabel')}
                      </Typography>
                      <ToggleButtonGroup
                        exclusive
                        size="small"
                        color="primary"
                        value={settings.overlay.visibility}
                        onChange={(
                          _,
                          value: AppProxyOverlayVisibility | null,
                        ) => {
                          if (value) {
                            void handleUpdateOverlay({ visibility: value })
                          }
                        }}
                      >
                        <ToggleButton value="active-only">
                          {t('app_proxy.page.overlay.visibilityActiveOnly')}
                        </ToggleButton>
                        <ToggleButton value="always">
                          {t('app_proxy.page.overlay.visibilityAlways')}
                        </ToggleButton>
                      </ToggleButtonGroup>
                    </Box>

                    <Box sx={{ minWidth: 220 }}>
                      <Typography
                        variant="body2"
                        sx={{ fontWeight: 600, mb: 1 }}
                      >
                        {t('app_proxy.page.overlay.appearanceLabel')}
                      </Typography>
                      <Stack
                        direction="row"
                        spacing={1}
                        sx={{ alignItems: 'center', flexWrap: 'wrap' }}
                      >
                        {OVERLAY_COLOR_PRESETS.map((preset) => {
                          const selected =
                            colorValue.toLowerCase() === preset.color
                          return (
                            <Tooltip key={preset.color} title={preset.label}>
                              <Box
                                component="button"
                                type="button"
                                onClick={() => {
                                  if (colorCommitTimerRef.current !== null) {
                                    window.clearTimeout(
                                      colorCommitTimerRef.current,
                                    )
                                    colorCommitTimerRef.current = null
                                  }
                                  setColorDraft(null)
                                  scheduleOverlayStylePreview(
                                    preset.color,
                                    opacityValue,
                                  )
                                  void handleUpdateOverlay({
                                    background_color: preset.color,
                                  })
                                }}
                                sx={{
                                  width: 24,
                                  height: 24,
                                  borderRadius: '50%',
                                  bgcolor: preset.color,
                                  border: selected ? '2px solid' : '1px solid',
                                  borderColor: selected
                                    ? 'primary.main'
                                    : 'divider',
                                  boxShadow: selected
                                    ? '0 0 0 2px rgba(25, 118, 210, 0.28)'
                                    : 'none',
                                  cursor: 'pointer',
                                  p: 0,
                                }}
                              />
                            </Tooltip>
                          )
                        })}
                        <Tooltip
                          title={t('app_proxy.page.overlay.customColor')}
                        >
                          <Box
                            component="input"
                            type="color"
                            value={colorValue}
                            onChange={(
                              e: React.ChangeEvent<HTMLInputElement>,
                            ) => {
                              const nextColor = e.target.value
                              setColorDraft(nextColor)
                              scheduleOverlayStylePreview(
                                nextColor,
                                opacityValue,
                              )
                              if (colorCommitTimerRef.current !== null) {
                                window.clearTimeout(colorCommitTimerRef.current)
                              }
                              colorCommitTimerRef.current = window.setTimeout(
                                () => {
                                  colorCommitTimerRef.current = null
                                  setColorDraft(null)
                                  void handleUpdateOverlay({
                                    background_color: nextColor,
                                  })
                                },
                                250,
                              )
                            }}
                            onBlur={() => {
                              if (colorCommitTimerRef.current !== null) {
                                window.clearTimeout(colorCommitTimerRef.current)
                                colorCommitTimerRef.current = null
                              }
                              if (colorDraft) {
                                const toSave = colorDraft
                                setColorDraft(null)
                                void handleUpdateOverlay({
                                  background_color: toSave,
                                })
                              }
                            }}
                            sx={{
                              width: 26,
                              height: 26,
                              p: 0,
                              border: '1px solid',
                              borderColor: 'divider',
                              borderRadius: 1,
                              bgcolor: 'transparent',
                              cursor: 'pointer',
                            }}
                          />
                        </Tooltip>
                        <Stack
                          direction="row"
                          spacing={1}
                          sx={{ alignItems: 'center', minWidth: 120, ml: 0.5 }}
                        >
                          <Typography variant="caption" color="text.secondary">
                            {t('app_proxy.page.overlay.opacity')}
                          </Typography>
                          <Slider
                            size="small"
                            min={20}
                            max={100}
                            value={opacityValue}
                            onChange={(_, val) => {
                              if (typeof val === 'number') {
                                setOpacityDraft(val)
                                scheduleOverlayStylePreview(colorValue, val)
                              }
                            }}
                            onChangeCommitted={(_, val) => {
                              if (typeof val === 'number') {
                                setOpacityDraft(null)
                                scheduleOverlayStylePreview(colorValue, val)
                                void handleUpdateOverlay({ opacity: val })
                              }
                            }}
                            sx={{ width: 84 }}
                          />
                          <Typography
                            variant="caption"
                            color="text.secondary"
                            sx={{ minWidth: 30 }}
                          >
                            {opacityValue}%
                          </Typography>
                        </Stack>
                      </Stack>
                    </Box>
                  </Stack>

                  <Box>
                    <Stack
                      direction="row"
                      spacing={1}
                      sx={{
                        alignItems: 'center',
                        justifyContent: 'space-between',
                        mb: 1,
                      }}
                    >
                      <Typography variant="body2" sx={{ fontWeight: 600 }}>
                        {t('app_proxy.page.overlay.appsLabel')}
                      </Typography>
                      {settings.rules.length > 0 && (
                        <Stack direction="row" spacing={0.5}>
                          <Button
                            size="small"
                            onClick={() => void handleSetAllRulesOverlay(true)}
                          >
                            {t('app_proxy.page.overlay.selectAll')}
                          </Button>
                          <Button
                            size="small"
                            onClick={() => void handleSetAllRulesOverlay(false)}
                          >
                            {t('app_proxy.page.overlay.selectNone')}
                          </Button>
                        </Stack>
                      )}
                    </Stack>

                    {settings.rules.length === 0 ? (
                      <Typography variant="caption" color="text.secondary">
                        {t('app_proxy.page.overlay.emptyApps')}
                      </Typography>
                    ) : (
                      <Stack
                        direction="row"
                        spacing={0.75}
                        useFlexGap
                        sx={{ flexWrap: 'wrap' }}
                      >
                        {settings.rules.map((rule) => (
                          <Chip
                            key={rule.id}
                            size="small"
                            clickable
                            disabled={!rule.enabled}
                            color={rule.show_overlay ? 'primary' : 'default'}
                            variant={rule.show_overlay ? 'filled' : 'outlined'}
                            label={rule.process_name}
                            onClick={() =>
                              void handleToggleRuleOverlay(
                                rule.id,
                                !rule.show_overlay,
                              )
                            }
                          />
                        ))}
                      </Stack>
                    )}
                  </Box>
                </Stack>

                <Box sx={{ flexShrink: 0 }}>
                  <Typography variant="body2" sx={{ fontWeight: 600, mb: 1 }}>
                    {t('app_proxy.page.overlay.positionLabel')}
                  </Typography>
                  <Box
                    sx={{
                      display: 'grid',
                      gridTemplateColumns: 'repeat(3, 74px)',
                      gridTemplateRows: 'repeat(3, 36px)',
                      gap: 0.75,
                      p: 1,
                      borderRadius: 2,
                      border: 1,
                      borderColor: 'divider',
                      bgcolor: 'action.hover',
                    }}
                  >
                    {OVERLAY_GRID_CELLS.map((cell) => {
                      if (cell.kind === 'center') {
                        return (
                          <Box
                            key="center"
                            sx={{
                              display: 'flex',
                              alignItems: 'center',
                              justifyContent: 'center',
                              borderRadius: 1.25,
                              border: '1px dashed',
                              borderColor: 'divider',
                              color: 'text.disabled',
                              fontSize: 11,
                              userSelect: 'none',
                            }}
                          >
                            {t('app_proxy.page.overlay.centerWindow')}
                          </Box>
                        )
                      }
                      const selected = settings.overlay.position === cell.value
                      return (
                        <Button
                          key={cell.value}
                          size="small"
                          variant={selected ? 'contained' : 'outlined'}
                          color={selected ? 'primary' : 'inherit'}
                          sx={{
                            minWidth: 0,
                            px: 0.5,
                            fontSize: 12,
                            borderRadius: 1.25,
                            borderColor: selected ? 'primary.main' : 'divider',
                            bgcolor: selected
                              ? 'primary.main'
                              : 'background.paper',
                          }}
                          onClick={() =>
                            void handleUpdateOverlay({ position: cell.value })
                          }
                        >
                          {t(cell.labelKey as never)}
                        </Button>
                      )
                    })}
                  </Box>
                </Box>
              </Stack>
            </Collapse>
          </CardContent>
        </Card>

        <Card variant="outlined">
          <Box
            sx={{
              borderBottom: 1,
              borderColor: 'divider',
              px: 2,
              display: 'flex',
              alignItems: 'center',
              justifyContent: 'space-between',
            }}
          >
            <Tabs
              value={activeTab}
              onChange={(_, value: 'rules' | 'flows') => setActiveTab(value)}
            >
              <Tab
                value="rules"
                label={`${t('app_proxy.page.tabs.rules')} (${settings.rules.length})`}
              />
              <Tab
                value="flows"
                label={`${t('app_proxy.page.tabs.flows')} (${flows.length})`}
              />
            </Tabs>

            <Tooltip title={t('app_proxy.page.status.refresh')}>
              <IconButton
                size="small"
                onClick={() => {
                  void refreshStatus()
                  if (activeTab === 'flows') void refreshFlows()
                }}
              >
                <RefreshRoundedIcon fontSize="small" />
              </IconButton>
            </Tooltip>
          </Box>

          {activeTab === 'rules' ? (
            <TableContainer>
              <Table size="small">
                <TableHead>
                  <TableRow>
                    <TableCell width={64}>
                      {t('app_proxy.page.table.enabled')}
                    </TableCell>
                    <TableCell width={72}>
                      {t('app_proxy.page.table.overlay')}
                    </TableCell>
                    <TableCell>{t('app_proxy.page.table.process')}</TableCell>
                    <TableCell>{t('app_proxy.page.table.route')}</TableCell>
                    <TableCell width={110}>
                      {t('app_proxy.page.table.protocol')}
                    </TableCell>
                    <TableCell>{t('app_proxy.page.table.filters')}</TableCell>
                    <TableCell width={120}>
                      {t('app_proxy.page.table.port')}
                    </TableCell>
                    <TableCell align="right" width={160}>
                      {t('app_proxy.page.table.actions')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {settings.rules.length === 0 ? (
                    <TableRow>
                      <TableCell colSpan={8} align="center" sx={{ py: 5 }}>
                        <Typography variant="body2" color="text.secondary">
                          {t('app_proxy.page.table.emptyRules')}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  ) : (
                    settings.rules.map((rule, index) => (
                      <TableRow key={rule.id} hover>
                        <TableCell>
                          <Switch
                            size="small"
                            checked={rule.enabled}
                            onChange={(_, checked) =>
                              void handleToggleRuleEnabled(rule.id, checked)
                            }
                          />
                        </TableCell>
                        <TableCell>
                          <Switch
                            size="small"
                            checked={rule.show_overlay}
                            disabled={!rule.enabled}
                            onChange={(_, checked) =>
                              void handleToggleRuleOverlay(rule.id, checked)
                            }
                          />
                        </TableCell>
                        <TableCell>
                          <Typography variant="body2" sx={{ fontWeight: 600 }}>
                            {rule.process_name}
                          </Typography>
                          {rule.note && (
                            <Typography
                              variant="caption"
                              color="text.secondary"
                            >
                              {rule.note}
                            </Typography>
                          )}
                        </TableCell>
                        <TableCell>{renderModeChip(rule)}</TableCell>
                        <TableCell>
                          <Chip
                            size="small"
                            variant="outlined"
                            label={getProtocolLabel(rule.protocol)}
                          />
                        </TableCell>
                        <TableCell>{renderFiltersSummary(rule)}</TableCell>
                        <TableCell>{renderPortBadge(rule)}</TableCell>
                        <TableCell align="right">
                          <Tooltip title={t('app_proxy.page.actions.moveUp')}>
                            <span>
                              <IconButton
                                size="small"
                                disabled={index === 0}
                                onClick={() => void handleMoveRule(index, -1)}
                              >
                                <ArrowUpwardRoundedIcon fontSize="small" />
                              </IconButton>
                            </span>
                          </Tooltip>
                          <Tooltip title={t('app_proxy.page.actions.moveDown')}>
                            <span>
                              <IconButton
                                size="small"
                                disabled={index === settings.rules.length - 1}
                                onClick={() => void handleMoveRule(index, 1)}
                              >
                                <ArrowDownwardRoundedIcon fontSize="small" />
                              </IconButton>
                            </span>
                          </Tooltip>
                          <Tooltip title={t('app_proxy.page.actions.edit')}>
                            <IconButton
                              size="small"
                              onClick={() => openEditRuleDialog(rule)}
                            >
                              <EditOutlinedIcon fontSize="small" />
                            </IconButton>
                          </Tooltip>
                          <Tooltip title={t('app_proxy.page.actions.delete')}>
                            <IconButton
                              size="small"
                              color="error"
                              onClick={() => void handleDeleteRule(rule.id)}
                            >
                              <DeleteOutlineRoundedIcon fontSize="small" />
                            </IconButton>
                          </Tooltip>
                        </TableCell>
                      </TableRow>
                    ))
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          ) : (
            <TableContainer>
              <Table size="small">
                <TableHead>
                  <TableRow>
                    <TableCell>{t('app_proxy.page.flows.process')}</TableCell>
                    <TableCell>
                      {t('app_proxy.page.flows.destination')}
                    </TableCell>
                    <TableCell width={90}>
                      {t('app_proxy.page.flows.protocol')}
                    </TableCell>
                    <TableCell width={180}>
                      {t('app_proxy.page.flows.traffic')}
                    </TableCell>
                    <TableCell width={100}>
                      {t('app_proxy.page.flows.age')}
                    </TableCell>
                  </TableRow>
                </TableHead>
                <TableBody>
                  {flows.length === 0 ? (
                    <TableRow>
                      <TableCell colSpan={5} align="center" sx={{ py: 5 }}>
                        <Typography variant="body2" color="text.secondary">
                          {t('app_proxy.page.table.emptyFlows')}
                        </Typography>
                      </TableCell>
                    </TableRow>
                  ) : (
                    flows.map((flow) => (
                      <TableRow key={flow.id} hover>
                        <TableCell>
                          <Typography variant="body2" sx={{ fontWeight: 500 }}>
                            {flow.process_name || '-'}
                          </Typography>
                          <Typography variant="caption" color="text.secondary">
                            PID {flow.pid}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography variant="body2">
                            {flow.host}:{flow.port}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Chip
                            size="small"
                            variant="outlined"
                            label={flow.is_udp ? 'UDP' : 'TCP'}
                          />
                        </TableCell>
                        <TableCell>
                          <Typography variant="caption" component="div">
                            ↑ {formatBytes(flow.sent)}
                          </Typography>
                          <Typography variant="caption" color="text.secondary">
                            ↓ {formatBytes(flow.received)}
                          </Typography>
                        </TableCell>
                        <TableCell>
                          <Typography variant="caption">
                            {formatAge(flow.age_ms)}
                          </Typography>
                        </TableCell>
                      </TableRow>
                    ))
                  )}
                </TableBody>
              </Table>
            </TableContainer>
          )}
        </Card>
      </Box>

      <Dialog
        open={ruleDialogOpen}
        onClose={() => setRuleDialogOpen(false)}
        maxWidth="sm"
        fullWidth
      >
        <DialogTitle>
          {editingRuleId
            ? t('app_proxy.page.dialog.editTitle')
            : t('app_proxy.page.dialog.addTitle')}
        </DialogTitle>
        <DialogContent
          sx={{ display: 'flex', flexDirection: 'column', gap: 2, pt: 1 }}
        >
          <Stack
            direction="row"
            spacing={1}
            sx={{ alignItems: 'center', mt: 1 }}
          >
            <TextField
              fullWidth
              size="small"
              label={t('app_proxy.page.dialog.processName')}
              value={draftRule.process_name}
              onChange={(e) =>
                setDraftRule((prev) => ({
                  ...prev,
                  process_name: e.target.value,
                }))
              }
            />
            <Tooltip title={t('app_proxy.page.actions.pickProcess')}>
              <IconButton onClick={() => void openProcessPicker('dialog')}>
                <AppsRoundedIcon />
              </IconButton>
            </Tooltip>
            <Tooltip title={t('app_proxy.page.actions.browseExe')}>
              <IconButton onClick={() => void handleBrowseExe()}>
                <FolderOpenOutlinedIcon />
              </IconButton>
            </Tooltip>
          </Stack>

          <FormControl size="small" fullWidth>
            <InputLabel>{t('app_proxy.page.dialog.routeMode')}</InputLabel>
            <Select
              label={t('app_proxy.page.dialog.routeMode')}
              value={draftRule.mode}
              onChange={(e) =>
                setDraftRule((prev) => ({
                  ...prev,
                  mode: e.target.value as AppProxyRuleMode,
                }))
              }
            >
              <MenuItem value="rules">
                {t('app_proxy.page.modes.rules')}
              </MenuItem>
              <MenuItem value="node">{t('app_proxy.page.modes.node')}</MenuItem>
              <MenuItem value="direct">
                {t('app_proxy.page.modes.direct')}
              </MenuItem>
              <MenuItem value="block">
                {t('app_proxy.page.modes.block')}
              </MenuItem>
            </Select>
          </FormControl>

          {draftRule.mode === 'node' && (
            <Autocomplete
              size="small"
              freeSolo
              options={nodeOptions}
              groupBy={(option) =>
                typeof option === 'string'
                  ? t('app_proxy.page.dialog.nodeSection')
                  : getOptionGroupLabel(option.category)
              }
              getOptionLabel={(option) =>
                typeof option === 'string' ? option : option.name
              }
              value={draftRule.target_node ?? ''}
              onInputChange={(_, value) =>
                setDraftRule((prev) => ({
                  ...prev,
                  target_node: value || undefined,
                }))
              }
              onChange={(_, value) =>
                setDraftRule((prev) => ({
                  ...prev,
                  target_node:
                    typeof value === 'string'
                      ? value || undefined
                      : (value?.name ?? undefined),
                }))
              }
              renderOption={(props, option) => {
                const { key: _optionKey, ...optionProps } = props
                return (
                  <li
                    key={`${option.category}-${option.name}`}
                    {...optionProps}
                  >
                    <Box>
                      <Typography variant="body2">{option.name}</Typography>
                      {option.subtitle && (
                        <Typography variant="caption" color="text.secondary">
                          {option.subtitle}
                        </Typography>
                      )}
                    </Box>
                  </li>
                )
              }}
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={t('app_proxy.page.dialog.targetNode')}
                  placeholder={t('app_proxy.page.dialog.targetNodePlaceholder')}
                />
              )}
            />
          )}

          <FormControl size="small" fullWidth>
            <InputLabel>{t('app_proxy.page.dialog.protocol')}</InputLabel>
            <Select
              label={t('app_proxy.page.dialog.protocol')}
              value={draftRule.protocol}
              onChange={(e) =>
                setDraftRule((prev) => ({
                  ...prev,
                  protocol: e.target.value as AppProxyProtocol,
                }))
              }
            >
              <MenuItem value="both">
                {t('app_proxy.page.protocols.both')}
              </MenuItem>
              <MenuItem value="tcp">
                {t('app_proxy.page.protocols.tcp')}
              </MenuItem>
              <MenuItem value="udp">
                {t('app_proxy.page.protocols.udp')}
              </MenuItem>
            </Select>
          </FormControl>

          <FormControlLabel
            control={
              <Checkbox
                size="small"
                checked={draftRule.show_overlay}
                onChange={(_, checked) =>
                  setDraftRule((prev) => ({
                    ...prev,
                    show_overlay: checked,
                  }))
                }
              />
            }
            label={
              <Typography variant="body2">
                {t('app_proxy.page.dialog.showOverlay')}
              </Typography>
            }
          />

          <TextField
            size="small"
            fullWidth
            label={t('app_proxy.page.dialog.note')}
            value={draftRule.note ?? ''}
            onChange={(e) =>
              setDraftRule((prev) => ({ ...prev, note: e.target.value }))
            }
          />

          <Button
            size="small"
            sx={{ alignSelf: 'flex-start' }}
            onClick={() => setShowAdvanced((prev) => !prev)}
          >
            {t('app_proxy.page.dialog.advanced')}
          </Button>

          <Collapse in={showAdvanced}>
            <Stack spacing={1.5}>
              <TextField
                size="small"
                fullWidth
                label={t('app_proxy.page.dialog.targetDomains')}
                value={draftRule.target_domains ?? ''}
                onChange={(e) =>
                  setDraftRule((prev) => ({
                    ...prev,
                    target_domains: e.target.value,
                  }))
                }
              />
              <TextField
                size="small"
                fullWidth
                label={t('app_proxy.page.dialog.targetHosts')}
                value={draftRule.target_hosts ?? ''}
                onChange={(e) =>
                  setDraftRule((prev) => ({
                    ...prev,
                    target_hosts: e.target.value,
                  }))
                }
              />
              <TextField
                size="small"
                fullWidth
                label={t('app_proxy.page.dialog.targetPorts')}
                value={draftRule.target_ports ?? ''}
                onChange={(e) =>
                  setDraftRule((prev) => ({
                    ...prev,
                    target_ports: e.target.value,
                  }))
                }
              />
              <FormControlLabel
                control={
                  <Checkbox
                    size="small"
                    checked={draftRule.localhost_via_proxy}
                    onChange={(_, checked) =>
                      setDraftRule((prev) => ({
                        ...prev,
                        localhost_via_proxy: checked,
                      }))
                    }
                  />
                }
                label={
                  <Typography variant="body2">
                    {t('app_proxy.page.dialog.localhostViaProxy')}
                  </Typography>
                }
              />
            </Stack>
          </Collapse>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setRuleDialogOpen(false)}>
            {t('app_proxy.page.actions.cancel')}
          </Button>
          <Button
            variant="contained"
            onClick={() => void handleSaveRuleDialog()}
          >
            {t('app_proxy.page.actions.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <Dialog
        open={pickerOpen}
        onClose={() => setPickerOpen(false)}
        maxWidth="sm"
        fullWidth
      >
        <DialogTitle>{t('app_proxy.page.picker.title')}</DialogTitle>
        <DialogContent>
          <TextField
            fullWidth
            size="small"
            sx={{ mt: 1, mb: 1.5 }}
            placeholder={t('app_proxy.page.picker.searchPlaceholder')}
            value={processSearch}
            onChange={(e) => setProcessSearch(e.target.value)}
          />
          <List dense sx={{ maxHeight: 360, overflow: 'auto' }}>
            {!pickerLoading && filteredProcesses.length === 0 ? (
              <ListItem>
                <ListItemText secondary={t('app_proxy.page.picker.empty')} />
              </ListItem>
            ) : (
              filteredProcesses.map((proc) => (
                <ListItem
                  key={`${proc.name}-${proc.pid}`}
                  disablePadding
                  secondaryAction={
                    <Button
                      size="small"
                      onClick={() => handlePickProcess(proc)}
                    >
                      {t('app_proxy.page.picker.add')}
                    </Button>
                  }
                >
                  <ListItemButton onClick={() => handlePickProcess(proc)}>
                    <ListItemText
                      primary={proc.name}
                      secondary={proc.path ?? `PID ${proc.pid}`}
                      slotProps={{ secondary: { noWrap: true } }}
                    />
                  </ListItemButton>
                </ListItem>
              ))
            )}
          </List>
        </DialogContent>
        <DialogActions>
          <Button onClick={() => setPickerOpen(false)}>
            {t('app_proxy.page.actions.cancel')}
          </Button>
        </DialogActions>
      </Dialog>
    </BasePage>
  )
}

export default AppProxyPage
