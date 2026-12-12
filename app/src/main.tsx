import '@fontsource-variable/exo-2'
import '@fontsource-variable/figtree'
import '@fontsource-variable/fraunces'
import '@fontsource-variable/fredoka'
import '@fontsource-variable/jetbrains-mono'
import '@fontsource-variable/nunito'
import '@fontsource-variable/outfit'
import '@fontsource-variable/space-grotesk'
import '@fontsource-variable/syne'
import '@fontsource/dm-serif-display'
import '@fontsource/ibm-plex-mono/400.css'
import '@fontsource/ibm-plex-mono/600.css'
import '@fontsource/ibm-plex-mono/700.css'
import '@fontsource/poiret-one'
import './styles/theme.css'

import { QueryClientProvider } from '@tanstack/react-query'
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import { createBrowserRouter, RouterProvider } from 'react-router'
import { createQueryClient } from './queryClient'
import { routes } from './routes'
import { applyCachedSkin } from './skins'

applyCachedSkin()
const queryClient = createQueryClient()
const router = createBrowserRouter(routes)

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <QueryClientProvider client={queryClient}>
      <RouterProvider router={router} />
    </QueryClientProvider>
  </StrictMode>,
)
