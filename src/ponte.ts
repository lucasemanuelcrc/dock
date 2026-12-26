import { invoke, isTauri } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

export type Pergunta = { question: string; header?: string; multiSelect?: boolean; options: { label: string; description?: string }[] }

export type Cartao = {
  id: number
  kind: 'pergunta' | 'permissao' | 'terminou' | 'esperando'
  session: string
  project: string
  title: string
  tool: string
  cwd: string
  input: any
  at: number
}

const base = { session: 's', cwd: 'C:\\exemplos\\loja-exemplo', project: 'loja-exemplo', title: 'Ajustar o carrinho', at: Date.now() }
const exemplos: Record<string, Cartao[]> = {
  pergunta: [{ ...base, id: 1, kind: 'pergunta', tool: 'AskUserQuestion', input: { questions: [{ question: 'Onde guardar o carrinho?', options: [{ label: 'No navegador', description: 'Fica só neste aparelho' }, { label: 'No banco', description: 'Acompanha a conta' }] }] } }],
  permissao: [{ ...base, id: 2, kind: 'permissao', tool: 'PowerShell', input: { command: 'npm install --save-dev vitest' } }],
  terminou: [{ ...base, id: 3, kind: 'terminou', tool: '', input: null }],
}
// No navegador comum (sem Tauri) mostra dados de exemplo: ?ver=pergunta | permissao | terminou
const exemplo = exemplos[new URLSearchParams(location.search).get('ver') ?? ''] ?? []

export function ouvir(aoMudar: (c: Cartao[]) => void) {
  if (!isTauri()) {
    aoMudar(exemplo)
    return () => {}
  }
  const parar = listen<Cartao[]>('cards', (e) => aoMudar(e.payload))
  parar.then(() => invoke<Cartao[]>('list')).then(aoMudar)
  return () => void parar.then((f) => f())
}

export function aoPedirPainel(abrir: () => void) {
  if (!isTauri()) return () => {}
  const parar = listen('abrir', abrir)
  return () => void parar.then((f) => f())
}

export function aoClicarFora(fechar: () => void) {
  if (!isTauri()) return () => {}
  const parar = listen('fora', fechar)
  return () => void parar.then((f) => f())
}

export function aoArrastar(chegou: () => void, saiu: () => void) {
  if (!isTauri()) return () => {}
  const parar = [listen('arrastando', chegou), listen('soltou', saiu)]
  return () => parar.forEach((p) => void p.then((f) => f()))
}

/** Lista que vem do programa: pega a atual e acompanha as mudanças. */
export function acompanhar<T>(evento: string, comando: string, aoMudar: (lista: T[]) => void) {
  if (!isTauri()) return () => {}
  const parar = listen<T[]>(evento, (e) => aoMudar(e.payload))
  parar.then(() => invoke<T[]>(comando)).then(aoMudar)
  return () => void parar.then((f) => f())
}

export const chamar = (comando: string, args?: Record<string, unknown>) =>
  isTauri() ? invoke(comando, args).catch((e) => console.warn(comando, e)) : Promise.resolve()
