import {
  AppsRounded,
  ComputerRounded,
  HelpOutlineRounded,
  PictureInPictureAltRounded,
  SettingsRounded,
  SvgIconComponent,
  TroubleshootRounded,
} from '@mui/icons-material'
import {
  Box,
  Fade,
  IconButton,
  Paper,
  Stack,
  Switch,
  Tooltip,
  Typography,
  alpha,
  useTheme,
} from '@mui/material'
import { FC, memo, useCallback, useMemo, useState } from 'react'
import { useTranslation } from 'react-i18next'
import { useNavigate } from 'react-router'

import ProxyControlSwitches from '@/components/shared/proxy-control-switches'
import { useSystemProxyState } from '@/hooks/use-system-proxy-state'
import { useSystemState } from '@/hooks/use-system-state'
import { useVerge } from '@/hooks/use-verge'
import { showNotice } from '@/services/notice-service'

const LOCAL_STORAGE_TAB_KEY = 'clash-verge-proxy-active-tab'

interface TabButtonProps {
  isActive: boolean
  onClick: () => void
  icon: SvgIconComponent
  label: string
  hasIndicator?: boolean
}

const TabButton: FC<TabButtonProps> = memo(
  ({ isActive, onClick, icon: Icon, label, hasIndicator = false }) => (
    <Paper
      elevation={isActive ? 2 : 0}
      onClick={onClick}
      sx={{
        cursor: 'pointer',
        px: 1.5,
        py: 1,
        display: 'flex',
        alignItems: 'center',
        justifyContent: 'center',
        gap: 0.75,
        bgcolor: isActive ? 'primary.main' : 'background.paper',
        color: isActive ? 'primary.contrastText' : 'text.primary',
        borderRadius: 1.5,
        flex: 1,
        maxWidth: 160,
        transition: 'all 0.2s ease-in-out',
        position: 'relative',
        '&:hover': {
          transform: 'translateY(-1px)',
          boxShadow: 1,
        },
        '&:after': isActive
          ? {
              content: '""',
              position: 'absolute',
              bottom: -9,
              left: '50%',
              width: 2,
              height: 9,
              bgcolor: 'primary.main',
              transform: 'translateX(-50%)',
            }
          : {},
      }}
    >
      <Icon fontSize="small" />
      <Typography
        variant="body2"
        noWrap
        sx={{ fontWeight: isActive ? 600 : 400 }}
      >
        {label}
      </Typography>
      {hasIndicator && (
        <Box
          sx={{
            width: 8,
            height: 8,
            borderRadius: '50%',
            bgcolor: isActive ? '#fff' : 'success.main',
            position: 'absolute',
            top: 7,
            right: 7,
          }}
        />
      )}
    </Paper>
  ),
)

interface TabDescriptionProps {
  description: string
  tooltipTitle: string
}

const TabDescription: FC<TabDescriptionProps> = memo(
  ({ description, tooltipTitle }) => (
    <Fade in={true} timeout={200}>
      <Typography
        variant="caption"
        component="div"
        sx={{
          width: '95%',
          textAlign: 'center',
          color: 'text.secondary',
          p: 0.8,
          borderRadius: 1,
          borderColor: 'primary.main',
          borderWidth: 1,
          borderStyle: 'solid',
          backgroundColor: 'background.paper',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          gap: 0.5,
          wordBreak: 'break-word',
          hyphens: 'auto',
        }}
      >
        {description}
        <Tooltip title={tooltipTitle}>
          <HelpOutlineRounded
            sx={{ fontSize: 14, opacity: 0.7, flexShrink: 0 }}
          />
        </Tooltip>
      </Typography>
    </Fade>
  ),
)

export const ProxyTunCard: FC = () => {
  const { t } = useTranslation()
  const theme = useTheme()
  const navigate = useNavigate()
  const [activeTab, setActiveTab] = useState<string>(
    () => localStorage.getItem(LOCAL_STORAGE_TAB_KEY) || 'system',
  )

  const { verge, patchVerge } = useVerge()
  const { isTunModeAvailable } = useSystemState()
  // Display the observed OS state, not the requested configuration.
  const { indicator: systemProxyIndicator } = useSystemProxyState()

  const { enable_tun_mode, app_proxy } = verge ?? {}
  const appProxyEnabled = Boolean(app_proxy?.enabled)
  const appProxyOverlayEnabled = Boolean(app_proxy?.overlay?.enabled)
  const appProxyActiveRulesCount = (app_proxy?.rules ?? []).filter(
    (rule) => rule.enabled,
  ).length

  const handleError = (err: unknown) => {
    showNotice.error(err)
  }

  const handleSystemTabClick = useCallback(() => {
    setActiveTab('system')
    localStorage.setItem(LOCAL_STORAGE_TAB_KEY, 'system')
  }, [])

  const handleTunTabClick = useCallback(() => {
    setActiveTab('tun')
    localStorage.setItem(LOCAL_STORAGE_TAB_KEY, 'tun')
  }, [])

  const handleAppProxyTabClick = useCallback(() => {
    setActiveTab('app-proxy')
    localStorage.setItem(LOCAL_STORAGE_TAB_KEY, 'app-proxy')
  }, [])

  const handleToggleAppProxy = useCallback(
    async (enabled: boolean) => {
      try {
        await patchVerge({
          app_proxy: {
            enabled,
            listener_base_port: app_proxy?.listener_base_port ?? 17890,
            relay_tcp_port: app_proxy?.relay_tcp_port ?? 34020,
            relay_udp_port: app_proxy?.relay_udp_port ?? 34021,
            send_domain_to_proxy: app_proxy?.send_domain_to_proxy ?? true,
            overlay: {
              enabled: app_proxy?.overlay?.enabled ?? false,
              position: app_proxy?.overlay?.position ?? 'bottom-right',
              visibility: app_proxy?.overlay?.visibility ?? 'active-only',
              background_color:
                app_proxy?.overlay?.background_color ?? '#ffffff',
              opacity: app_proxy?.overlay?.opacity ?? 78,
            },
            rules: app_proxy?.rules ?? [],
          },
        })
      } catch (err) {
        showNotice.error(err)
      }
    },
    [app_proxy, patchVerge],
  )

  const handleToggleAppOverlay = useCallback(async () => {
    try {
      await patchVerge({
        app_proxy: {
          enabled: app_proxy?.enabled ?? false,
          listener_base_port: app_proxy?.listener_base_port ?? 17890,
          relay_tcp_port: app_proxy?.relay_tcp_port ?? 34020,
          relay_udp_port: app_proxy?.relay_udp_port ?? 34021,
          send_domain_to_proxy: app_proxy?.send_domain_to_proxy ?? true,
          overlay: {
            enabled: !appProxyOverlayEnabled,
            position: app_proxy?.overlay?.position ?? 'bottom-right',
            visibility: app_proxy?.overlay?.visibility ?? 'active-only',
            background_color: app_proxy?.overlay?.background_color ?? '#ffffff',
            opacity: app_proxy?.overlay?.opacity ?? 78,
          },
          rules: app_proxy?.rules ?? [],
        },
      })
    } catch (err) {
      showNotice.error(err)
    }
  }, [app_proxy, appProxyOverlayEnabled, patchVerge])

  const tabDescription = useMemo(() => {
    if (activeTab === 'system') {
      return {
        text: systemProxyIndicator
          ? t('home.components.proxyTun.status.systemProxyEnabled')
          : t('home.components.proxyTun.status.systemProxyDisabled'),
        tooltip: t('home.components.proxyTun.tooltips.systemProxy'),
      }
    }
    if (activeTab === 'app-proxy') {
      return {
        text: appProxyEnabled
          ? t('home.components.proxyTun.status.appProxyEnabled', {
              count: appProxyActiveRulesCount,
            })
          : t('home.components.proxyTun.status.appProxyDisabled'),
        tooltip: t('home.components.proxyTun.tooltips.appProxy'),
      }
    }
    return {
      text: !isTunModeAvailable
        ? t('home.components.proxyTun.status.tunModeServiceRequired')
        : enable_tun_mode
          ? t('home.components.proxyTun.status.tunModeEnabled')
          : t('home.components.proxyTun.status.tunModeDisabled'),
      tooltip: t('home.components.proxyTun.tooltips.tunMode'),
    }
  }, [
    activeTab,
    systemProxyIndicator,
    appProxyEnabled,
    appProxyActiveRulesCount,
    enable_tun_mode,
    isTunModeAvailable,
    t,
  ])

  return (
    <Box sx={{ display: 'flex', flexDirection: 'column', width: '100%' }}>
      <Stack
        direction="row"
        spacing={1}
        sx={{
          display: 'flex',
          justifyContent: 'center',
          position: 'relative',
          zIndex: 2,
        }}
      >
        <TabButton
          isActive={activeTab === 'system'}
          onClick={handleSystemTabClick}
          icon={ComputerRounded}
          label={t('settings.sections.system.toggles.systemProxy')}
          hasIndicator={systemProxyIndicator}
        />
        <TabButton
          isActive={activeTab === 'tun'}
          onClick={handleTunTabClick}
          icon={TroubleshootRounded}
          label={t('settings.sections.system.toggles.tunMode')}
          hasIndicator={enable_tun_mode! && isTunModeAvailable}
        />
        <TabButton
          isActive={activeTab === 'app-proxy'}
          onClick={handleAppProxyTabClick}
          icon={AppsRounded}
          label={t('app_proxy.page.title')}
          hasIndicator={appProxyEnabled}
        />
      </Stack>

      <Box
        sx={{
          width: '100%',
          my: 1,
          position: 'relative',
          display: 'flex',
          justifyContent: 'center',
          overflow: 'visible',
        }}
      >
        <TabDescription
          description={tabDescription.text}
          tooltipTitle={tabDescription.tooltip}
        />
      </Box>

      <Box
        sx={{
          mt: 0,
          p: 1,
          bgcolor: alpha(theme.palette.primary.main, 0.04),
          borderRadius: 2,
        }}
      >
        {activeTab === 'app-proxy' ? (
          <Stack
            direction="row"
            spacing={1}
            sx={{
              alignItems: 'center',
              justifyContent: 'space-between',
              px: 1,
              py: 0.25,
            }}
          >
            <Stack direction="row" spacing={1} sx={{ alignItems: 'center' }}>
              <AppsRounded
                fontSize="small"
                color={appProxyEnabled ? 'primary' : 'action'}
              />
              <Typography variant="body2" sx={{ fontWeight: 500 }}>
                {t('app_proxy.page.title')}
              </Typography>
              <Tooltip
                title={t('home.components.proxyTun.tooltips.manageAppProxy')}
              >
                <IconButton
                  size="small"
                  onClick={() => void navigate('/app-proxy')}
                >
                  <SettingsRounded fontSize="small" />
                </IconButton>
              </Tooltip>
              <Tooltip
                title={t('home.components.proxyTun.tooltips.toggleAppOverlay')}
              >
                <IconButton
                  size="small"
                  color={appProxyOverlayEnabled ? 'primary' : 'default'}
                  onClick={() => void handleToggleAppOverlay()}
                >
                  <PictureInPictureAltRounded fontSize="small" />
                </IconButton>
              </Tooltip>
            </Stack>

            <Switch
              checked={appProxyEnabled}
              onChange={(_, checked) => void handleToggleAppProxy(checked)}
            />
          </Stack>
        ) : (
          <ProxyControlSwitches
            onError={handleError}
            label={
              activeTab === 'system'
                ? t('settings.sections.system.toggles.systemProxy')
                : t('settings.sections.system.toggles.tunMode')
            }
            noRightPadding={true}
          />
        )}
      </Box>
    </Box>
  )
}
