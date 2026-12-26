// A conta Prumo: o mesmo Supabase do Wallet, Stash e stack_. Só lê, exceto ao anotar no Stash.
import { createClient } from '@supabase/supabase-js'
import { caminhos, cobrancas, vencendo, type Fixo, type Item, type Lancado, type Passo, type Trilha } from './regras'
import { entender, limpar, quando } from './stash/entender.js'

const { VITE_SUPABASE_URL: url, VITE_SUPABASE_KEY: chave } = import.meta.env
export const supabase = url && chave ? createClient(url, chave) : null

export async function entrar(email: string, password: string) {
  const { error } = await supabase!.auth.signInWithPassword({ email, password })
  if (!error) return ''
  return error.code === 'invalid_credentials' ? 'E-mail ou senha incorretos.' : 'Não deu para entrar. Tente de novo.'
}

export const sair = () => supabase!.auth.signOut({ scope: 'local' })

// O Supabase devolve no máximo 1000 linhas por pedido.
async function ler<T>(tabela: string, colunas: string, ordem: string): Promise<T[]> {
  const linhas: T[] = []
  for (;;) {
    const { data, error } = await supabase!.from(tabela).select(colunas).order(ordem).range(linhas.length, linhas.length + 999)
    if (error) throw error
    linhas.push(...(data as T[]))
    if (data.length < 1000) return linhas
  }
}

export const hojeSP = () => new Intl.DateTimeFormat('en-CA', { timeZone: 'America/Sao_Paulo' }).format(new Date())

export const lerStash = async () => vencendo((await ler<{ item: Item }>('stash_items', 'item', 'id')).map((l) => l.item))

export const lerWallet = async () => {
  const [fixos, lancados] = await Promise.all([ler<Fixo>('recurring', '*', 'id'), ler<Lancado>('recurring_posts', 'recurring_id,month', 'recurring_id')])
  return cobrancas(fixos, lancados, hojeSP())
}

export const lerStack = async () => {
  const [trilhas, passos] = await Promise.all([ler<Trilha>('stack_trails', '*', 'id'), ler<Passo>('stack_steps', '*', 'id')])
  return caminhos(trilhas, passos)
}

/** Área que o Stash daria à frase; `null` quando ele perguntaria. */
export async function areaDe(texto: string): Promise<string | null> {
  const { data } = await supabase!.from('stash_prefs').select('aprendido').maybeSingle()
  return entender(texto, data?.aprendido ?? {}).area
}

export async function anotar(texto: string, area: string) {
  const q = quando(texto)
  const agora = Date.now()
  const item = { id: crypto.randomUUID(), texto: limpar(texto), original: texto, area, criado: agora, mudou: agora, prazo: q?.inicio ?? null, fim: q?.fim ?? null, forca: 0 }
  const { error } = await supabase!.from('stash_items').insert({ id: item.id, item })
  if (error) throw error
}
