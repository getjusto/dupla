import {StrictMode} from 'react'
import {createRoot} from 'react-dom/client'
import {App} from './App.tsx'
import {ErrorBoundary} from './components/ErrorBoundary.tsx'
import './styles.css'

// A file that nobody takes would replace the app with its content.
for (const name of ['dragover', 'drop'] as const) {
  window.addEventListener(name, event => {
    if (event.dataTransfer?.types.includes('Files')) event.preventDefault()
  })
}

const root = document.getElementById('root')
if (root) {
  createRoot(root).render(
    <StrictMode>
      <ErrorBoundary>
        <App />
      </ErrorBoundary>
    </StrictMode>,
  )
}
