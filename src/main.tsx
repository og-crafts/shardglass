import { createRoot } from 'react-dom/client'
import '@fontsource-variable/manrope'
import './tokens.css'
import '../kit/ui/kit.css'
import './app.css'
import './setup'
import { App } from './App'
createRoot(document.getElementById('root')!).render(<App />)
