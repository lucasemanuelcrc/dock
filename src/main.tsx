import '@fontsource-variable/outfit'
import '@fontsource/jetbrains-mono'
import { createRoot } from 'react-dom/client'
import Ilha from './Ilha'
import './estilo.css'

// Apaga o acesso à conta que versões antigas do Dock guardavam.
for (const chave of Object.keys(localStorage)) if (chave.startsWith('sb-')) localStorage.removeItem(chave)

createRoot(document.getElementById('raiz')!).render(<Ilha />)
