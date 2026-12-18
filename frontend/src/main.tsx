import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'
import App from './App'

const url = new URLSearchParams(location.search)
const roomId = url.get('r')
if (roomId) {
  const name = localStorage.getItem('blob-name') ?? ''
  // Store the invite so App can pick it up on first render.
  sessionStorage.setItem('blob-invite', roomId)
  sessionStorage.setItem('blob-invite-name', name)
}

createRoot(document.getElementById('root')!).render(
  <StrictMode>
    <App />
  </StrictMode>,
)
