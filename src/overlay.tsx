import './overlay.css'

import React from 'react'
import { createRoot } from 'react-dom/client'

import { AppProxyOverlayHud } from './components/app-proxy/overlay-hud'

const container = document.getElementById('overlay-root')
if (container) {
  createRoot(container).render(
    <React.StrictMode>
      <AppProxyOverlayHud />
    </React.StrictMode>,
  )
}
