import { getCurrentWindow } from '@tauri-apps/api/window'

import type { AppProxyOverlayStateView } from '@/services/cmds'

const OVERLAY_EVENT_NAME = 'app-proxy://overlay-state'

export const getCurrentOverlayWindowLabel = () => getCurrentWindow().label

export const subscribeAppProxyOverlayState = (
  onState: (state: AppProxyOverlayStateView) => void,
) => {
  let disposed = false
  let unlistenFn: (() => void) | null = null

  void getCurrentWindow()
    .listen<AppProxyOverlayStateView>(OVERLAY_EVENT_NAME, (event) => {
      if (!disposed) {
        onState(event.payload)
      }
    })
    .then((unlisten) => {
      if (disposed) {
        unlisten()
      } else {
        unlistenFn = unlisten
      }
    })

  return () => {
    disposed = true
    if (unlistenFn) {
      unlistenFn()
      unlistenFn = null
    }
  }
}
