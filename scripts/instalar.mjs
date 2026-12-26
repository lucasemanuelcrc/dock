// node scripts/instalar.mjs             mostra o que mudaria
// node scripts/instalar.mjs --aplicar   copia os programas e grava o settings.json (com cópia do anterior)
import assert from 'node:assert/strict'
import { copyFileSync, existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const EVENTOS = { PermissionRequest: 60, Stop: 5, UserPromptSubmit: 5 }
const ILHA_ANTIGA = 'http://127.0.0.1:47615/hook'

export function ajustar(settings, hookExe) {
  const novo = structuredClone(settings)
  novo.hooks ??= {}
  const nosso = (h) => h.url === ILHA_ANTIGA || h.command?.endsWith('dock-hook.exe')
  for (const [evento, grupos] of Object.entries(novo.hooks)) {
    novo.hooks[evento] = grupos.map((g) => ({ ...g, hooks: g.hooks.filter((h) => !nosso(h)) })).filter((g) => g.hooks.length)
    if (!novo.hooks[evento].length) delete novo.hooks[evento]
  }
  for (const [evento, timeout] of Object.entries(EVENTOS)) {
    ;(novo.hooks[evento] ??= []).push({ hooks: [{ type: 'command', command: hookExe, args: [], timeout }] })
  }
  return novo
}

function conferir() {
  const antes = { a: 1, hooks: { PreToolUse: [{ hooks: [{ type: 'command', command: 'rtk' }] }], Stop: [{ hooks: [{ type: 'http', url: ILHA_ANTIGA }] }] } }
  const depois = ajustar(antes, 'x/dock-hook.exe')
  assert.deepEqual(depois.hooks.PreToolUse, antes.hooks.PreToolUse)
  assert.equal(depois.hooks.Stop.length, 1)
  assert.equal(depois.a, 1)
  assert.deepEqual(ajustar(depois, 'x/dock-hook.exe'), depois)
}

conferir()
const raiz = fileURLToPath(new URL('..', import.meta.url))
const bin = join(homedir(), '.dock', 'bin')
const hookExe = join(bin, 'dock-hook.exe').replaceAll('\\', '/')
const arquivo = join(homedir(), '.claude', 'settings.json')
const atual = existsSync(arquivo) ? JSON.parse(readFileSync(arquivo, 'utf8')) : {}
const novo = ajustar(atual, hookExe)
// Só a parte dos hooks, sem os tokens da ilha antiga.
const mostrar = (s) => JSON.stringify(s.hooks ?? {}, (k, v) => (k === 'X-Ilha-Token' ? '(oculto)' : v), 2)

console.log(`Arquivo: ${arquivo}\n\n--- hooks hoje\n${mostrar(atual)}\n\n+++ hooks depois\n${mostrar(novo)}\n`)
if (!process.argv.includes('--aplicar')) {
  console.log('Nada foi alterado. Use --aplicar para gravar.')
} else {
  mkdirSync(bin, { recursive: true })
  for (const exe of ['dock.exe', 'dock-hook.exe']) copyFileSync(join(raiz, 'src-tauri', 'target', 'release', exe), join(bin, exe))
  if (existsSync(arquivo) && !existsSync(`${arquivo}.antes-do-dock`)) copyFileSync(arquivo, `${arquivo}.antes-do-dock`)
  writeFileSync(arquivo, JSON.stringify(novo, null, 2))
  console.log(`Instalado. Abra ${join(bin, 'dock.exe')}`)
}
