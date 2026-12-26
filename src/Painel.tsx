import { useEffect, useState, type FormEvent, type ReactNode } from 'react'
import { aoClicarFora, chamar } from './ponte'
import { anotar, areaDe, entrar, lerStack, lerStash, lerWallet, sair, supabase } from './prumo'
import { PALPITES } from './stash/entender.js'

export const SISTEMAS = { claude: 'Claude', stash: 'Stash', wallet: 'Wallet', stack: 'stack_', ajustes: 'Ajustes' }
export type Aba = keyof typeof SISTEMAS

// No navegador, ?exemplo mostra o painel com dados inventados, sem login.
export const EXEMPLO = new URLSearchParams(location.search).has('exemplo')
const amostra = {
  stash: [{ id: '1', texto: 'Entregar trabalho de exemplo', area: 'Faculdade', atrasado: false }],
  wallet: [{ id: '1', nome: 'Assinatura de exemplo', cents: 2990, data: '2026-12-28', em: 2 }],
  stack: [{ id: '1', nome: 'Trilha de exemplo', parei: 'Variáveis', proximo: 'Funções', feitos: 2, total: 8 }],
}

export const reais = (cents: number) => (cents / 100).toLocaleString('pt-BR', { style: 'currency', currency: 'BRL' })
export const quandoCai = (em: number) => (em === 1 ? 'amanhã' : `em ${em} dias`)
/** Só a ilha pede o foco quando há onde digitar. */
export const digitar = { onMouseDown: (e: React.MouseEvent<HTMLInputElement>) => {
  const campo = e.currentTarget
  void chamar('typing', { on: true }).then(() => campo.focus())
} }

export function useLogado() {
  const [logado, setLogado] = useState(EXEMPLO)
  useEffect(() => {
    if (EXEMPLO || !supabase) return
    const { data } = supabase.auth.onAuthStateChange((_, sessao) => setLogado(!!sessao))
    return () => data.subscription.unsubscribe()
  }, [])
  return logado
}

function useLeitura<T>(ler: () => Promise<T>, exemplo: T) {
  const [dados, setDados] = useState<T | undefined>(EXEMPLO ? exemplo : undefined)
  const [erro, setErro] = useState(false)
  const carregar = () => {
    if (EXEMPLO) return
    setErro(false)
    ler().then(setDados, () => setErro(true))
  }
  useEffect(carregar, [])
  return { dados, erro, carregar }
}

function Lista<T>({ leitura, vazio, children }: { leitura: { dados?: T[]; erro: boolean; carregar: () => void }; vazio: string; children: (item: T) => ReactNode }) {
  if (leitura.erro)
    return (
      <p className="vazio">
        Não consegui buscar. <button className="link" onClick={leitura.carregar}>Tentar de novo</button>
      </p>
    )
  if (!leitura.dados) return <p className="vazio">Buscando…</p>
  if (!leitura.dados.length) return <p className="vazio">{vazio}</p>
  return <>{leitura.dados.map(children)}</>
}

function Stash() {
  const leitura = useLeitura(lerStash, amostra.stash)
  const [texto, setTexto] = useState('')
  const [perguntar, setPerguntar] = useState(false)
  const [recado, setRecado] = useState('')

  async function guardar(area: string) {
    try {
      if (!EXEMPLO) await anotar(texto.trim(), area)
      setRecado(`Guardado em ${area}.`)
      setTexto('')
      setPerguntar(false)
      leitura.carregar()
    } catch {
      setRecado('Não consegui guardar. O texto continua aqui.')
    }
  }

  async function enviar(e: FormEvent) {
    e.preventDefault()
    if (!texto.trim()) return
    const area = EXEMPLO ? null : await areaDe(texto.trim()).catch(() => null)
    if (area) await guardar(area)
    else setPerguntar(true)
  }

  return (
    <>
      <form className="anotar" onSubmit={enviar}>
        <input {...digitar} value={texto} maxLength={3000} placeholder="Anotar uma frase no Stash" aria-label="Anotar uma frase no Stash" onChange={(e) => (setTexto(e.target.value), setRecado(''), setPerguntar(false))} />
        <button className="btn forte" disabled={!texto.trim()}>Guardar</button>
      </form>
      {perguntar && (
        <div className="areas" role="group" aria-label="Em qual área?">
          <span>Em qual área?</span>
          {[...Object.keys(PALPITES), 'Ideias'].filter((a, i, todas) => todas.indexOf(a) === i).map((a) => (
            <button key={a} className="chip" onClick={() => guardar(a)}>{a}</button>
          ))}
        </div>
      )}
      <p className="recado" role="status">{recado}</p>
      <Lista leitura={leitura} vazio="Nada vence hoje.">
        {(i) => (
          <div className="linha" key={i.id}>
            <i className="ponto" />
            <b>{i.texto}</b>
            <em>{i.atrasado ? 'atrasado' : 'hoje'}</em>
          </div>
        )}
      </Lista>
    </>
  )
}

function Wallet() {
  const leitura = useLeitura(lerWallet, amostra.wallet)
  return (
    <Lista leitura={leitura} vazio="Nenhuma cobrança nos próximos 5 dias.">
      {(c) => (
        <div className="linha" key={c.id + c.data}>
          <i className="ponto" />
          <b>{c.nome}</b>
          <span>{quandoCai(c.em)}</span>
          <em>{reais(c.cents)}</em>
        </div>
      )}
    </Lista>
  )
}

function Stack() {
  const leitura = useLeitura(lerStack, amostra.stack)
  return (
    <Lista leitura={leitura} vazio="Nenhuma trilha em andamento.">
      {(t) => (
        <div className="trilha" key={t.id}>
          <div className="linha">
            <i className="ponto" />
            <b>{t.nome}</b>
            <em>{t.feitos} de {t.total}</em>
          </div>
          <p>Próximo: <b>{t.proximo}</b></p>
          {t.parei && <p>Parei em: {t.parei}</p>}
        </div>
      )}
    </Lista>
  )
}

const POSICOES = { cima: 'Em cima', baixo: 'Embaixo', esquerda: 'Esquerda', direita: 'Direita', movel: 'Móvel' }
type Config = { modo: keyof typeof POSICOES; travado: boolean; som: boolean; windows: boolean }

function Ajustes() {
  const [c, setC] = useState<Config>({ modo: 'cima', travado: false, som: true, windows: false })
  const pedir = (comando: string, args?: Record<string, unknown>) => void chamar(comando, args).then((novo) => novo && setC(novo as Config))
  useEffect(() => pedir('config'), [])

  return (
    <div className="ajustes">
      <p id="onde">Onde o Dock fica</p>
      <div className="areas" role="group" aria-labelledby="onde">
        {(Object.keys(POSICOES) as Config['modo'][]).map((m) => (
          <button key={m} className="chip" aria-pressed={c.modo === m} onClick={() => pedir('set_position', { mode: m, locked: c.travado })}>{POSICOES[m]}</button>
        ))}
      </div>
      {c.modo === 'movel' && (
        <>
          <label>
            <input type="checkbox" checked={c.travado} onChange={(e) => pedir('set_position', { mode: c.modo, locked: e.target.checked })} />
            Travar onde está
          </label>
          <p className="dica">{c.travado ? 'Destrave para arrastar.' : 'Feche o painel e arraste a pílula. Ela anda em linha reta.'}</p>
        </>
      )}
      <label>
        <input type="checkbox" checked={c.som} onChange={() => pedir('sound')} />
        Som nos avisos
      </label>
      <label>
        <input type="checkbox" checked={c.windows} onChange={(e) => pedir('set_autostart', { on: e.target.checked })} />
        Abrir com o Windows
      </label>
    </div>
  )
}

function Entrar() {
  const [erro, setErro] = useState('')
  const [indo, setIndo] = useState(false)
  if (!supabase) return <p className="vazio">Falta o arquivo .env.local com o endereço da conta.</p>

  async function enviar(e: FormEvent<HTMLFormElement>) {
    e.preventDefault()
    const f = new FormData(e.currentTarget)
    setIndo(true)
    setErro(await entrar(String(f.get('email')), String(f.get('senha'))))
    setIndo(false)
  }

  return (
    <form className="entrar" onSubmit={enviar}>
      <p>Entre com a mesma conta do Wallet, Stash e stack_.</p>
      <input {...digitar} name="email" type="email" required autoComplete="username" placeholder="E-mail" aria-label="E-mail" />
      <input {...digitar} name="senha" type="password" required autoComplete="current-password" placeholder="Senha" aria-label="Senha" />
      <button className="btn forte" disabled={indo}>{indo ? 'Entrando…' : 'Entrar'}</button>
      <p className="recado" role="alert">{erro}</p>
    </form>
  )
}

export default function Painel({ aba, setAba, fechar, claude }: { aba: Aba; setAba: (a: Aba) => void; fechar: () => void; claude: ReactNode }) {
  const logado = useLogado()
  useEffect(() => {
    void chamar('panel', { open: true })
    const parar = aoClicarFora(fechar)
    return () => {
      parar()
      void chamar('panel', { open: false })
      void chamar('typing', { on: false })
    }
  }, [])

  return (
    <div className="ilha aberta painel" data-sistema={aba} onKeyDown={(e) => e.key === 'Escape' && fechar()}>
      <nav>
        {(Object.keys(SISTEMAS) as Aba[]).map((a) => (
          <button key={a} data-sistema={a} aria-current={a === aba ? 'page' : undefined} onClick={() => setAba(a)}>{SISTEMAS[a]}</button>
        ))}
        <button className="fim" aria-label="Fechar" onClick={fechar}>✕</button>
      </nav>
      <div className="corpo">
        {aba === 'claude' ? claude : aba === 'ajustes' ? <Ajustes /> : !logado ? <Entrar /> : aba === 'stash' ? <Stash /> : aba === 'wallet' ? <Wallet /> : <Stack />}
      </div>
      <footer>
        <span>Um produto Prumo</span>
        {logado && !EXEMPLO ? <button className="link" onClick={() => sair()}>Sair da conta</button> : <span />}
      </footer>
    </div>
  )
}
