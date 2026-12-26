import '@fontsource-variable/outfit'
import '@fontsource/jetbrains-mono'
import { createRoot } from 'react-dom/client'
import Ilha from './Ilha'
import './estilo.css'

createRoot(document.getElementById('raiz')!).render(<Ilha />)
