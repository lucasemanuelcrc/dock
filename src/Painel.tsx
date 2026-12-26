import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from 'react'
import { convertFileSrc } from '@tauri-apps/api/core'
import Conexao from './Conexao'
import Deslizar, { Lixeira } from './Deslizar'
import { acompanhar, aoClicarFora, chamar } from './ponte'

export const SISTEMAS = { claude: 'Claude', arquivos: 'Arquivos', copiados: 'Copiados', ajustes: 'Ajustes' }
export type Aba = keyof typeof SISTEMAS

type Arquivo = { path: string; name: string; dir: boolean; image: boolean; missing: boolean }

function useLista<T>(evento: string, comando: string) {
  const [lista, setLista] = useState<T[]>([])
  useEffect(() => acompanhar<T>(evento, comando, setLista), [])
  return lista
}

/** Nome cortado no meio, para o começo e a extensão continuarem visíveis. */
const curto = (nome: string) => (nome.length > 16 ? `${nome.slice(0, 7)}…${nome.slice(-8)}` : nome)
const tipo = (a: Arquivo) => (a.dir ? 'PASTA' : a.name.includes('.') ? a.name.split('.').pop()!.slice(0, 4).toUpperCase() : 'ARQ')

function Arquivos({ arquivos }: { arquivos: Arquivo[] }) {
  const inicio = useRef<{ x: number; y: number }>(undefined)
  const [saindo, setSaindo] = useState<string>()

  // Só vira arrasto depois de o mouse andar um pouco com o botão apertado.
  const arrastar = (a: Arquivo, e: React.PointerEvent) => {
    const i = inicio.current
    if (!i || e.buttons !== 1 || Math.hypot(e.clientX - i.x, e.clientY - i.y) < 4) return
    inicio.current = undefined
    void chamar('shelf_drag', { path: a.path })
  }

  if (!arquivos.length) return <p className="vazio">Arraste um arquivo até aqui. Depois é só arrastar para onde quiser.</p>
  return (
    <div className="rolagem fichas">
      {arquivos.map((a, i) => (
        <div
          className={`ficha${a.missing ? ' sumiu' : ''}${saindo === a.path ? ' saindo' : ''}`}
          key={a.path}
          style={{ animationDelay: saindo === a.path ? '0ms' : `${Math.min(i, 8) * 45}ms` }}
          onAnimationEnd={(e) => e.animationName === 'encolher' && void chamar('shelf_remove', { path: a.path })}
        >
          <div
            className="pega"
            title={a.missing ? `${a.name}: não está mais no lugar` : a.name}
            onPointerDown={(e) => (inicio.current = { x: e.clientX, y: e.clientY })}
            onPointerMove={(e) => arrastar(a, e)}
          >
            <div className="mini">{a.image && !a.missing ? <img src={convertFileSrc(a.path)} alt="" draggable={false} /> : tipo(a)}</div>
            <span>{curto(a.name)}</span>
          </div>
          <button className="x" aria-label={`Tirar ${a.name} da prateleira`} onClick={() => setSaindo(a.path)}>✕</button>
        </div>
      ))}
    </div>
  )
}

function Copiados({ textos }: { textos: string[] }) {
  const [copiado, setCopiado] = useState<string>()

  if (!textos.length) return <p className="vazio">O que você copiar aparece aqui e some quando o Dock fecha.</p>
  return (
    <div className="rolagem">
      {textos.map((t) => (
        <Deslizar key={t} rotulo="Apagar este texto" apagar={() => void chamar('copies_remove', { text: t })}>
          <button className="copia" onClick={async () => (await chamar('copy_again', { text: t })) === true && setCopiado(t)}>
            <span>{t.slice(0, 300)}</span>
            <em>{copiado === t ? 'copiado' : 'copiar'}</em>
          </button>
        </Deslizar>
      ))}
    </div>
  )
}

const POSICOES = { cima: 'Em cima', baixo: 'Embaixo', esquerda: 'Esquerda', direita: 'Direita', movel: 'Móvel' }
type Config = { modo: keyof typeof POSICOES; travado: boolean; som: boolean; windows: boolean; copias: boolean }

function Ajustes() {
  const [c, setC] = useState<Config>({ modo: 'cima', travado: false, som: true, windows: false, copias: true })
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
        <input type="checkbox" checked={c.copias} onChange={(e) => pedir('set_history', { on: e.target.checked })} />
        Guardar o que eu copiar
      </label>
      <label>
        <input type="checkbox" checked={c.som} onChange={() => pedir('sound')} />
        Som nos avisos
      </label>
      <label>
        <input type="checkbox" checked={c.windows} onChange={(e) => pedir('set_autostart', { on: e.target.checked })} />
        Abrir com o Windows
      </label>
      <Conexao />
    </div>
  )
}

export default function Painel({ aba, setAba, fechar: fecharJa, claude, avisos, soltar }: { soltar: boolean; aba: Aba; setAba: (a: Aba) => void; fechar: () => void; claude: ReactNode; avisos: number[] }) {
  const arquivos = useLista<Arquivo>('shelf', 'shelf_list')
  const textos = useLista<string>('copies', 'copies_list')
  // Apagar tudo só vale depois de 5 segundos (ou ao sair da aba), para dar tempo de desfazer.
  const [apagando, setApagando] = useState<() => void>()
  const desfez = useRef(false)
  // Só fecha de verdade quando a animação de encolher termina.
  const [fechando, setFechando] = useState(false)
  const fechar = () => setFechando(true)
  const nav = useRef<HTMLElement>(null)
  const [barra, setBarra] = useState<{ left: number; width: number }>()

  useLayoutEffect(() => {
    const medir = () => {
      const b = nav.current?.querySelector<HTMLElement>('[aria-current]')
      if (b) setBarra({ left: b.offsetLeft, width: b.offsetWidth })
    }
    medir()
    // A fonte pode chegar depois e mudar a largura das abas.
    void document.fonts.ready.then(medir)
  }, [aba])

  useEffect(() => {
    if (!apagando) return
    desfez.current = false
    const t = setTimeout(() => setApagando(undefined), 5000)
    return () => {
      clearTimeout(t)
      if (!desfez.current) apagando()
    }
  }, [apagando])

  useEffect(() => {
    void chamar('panel', { open: true })
    const parar = aoClicarFora(fechar)
    return () => {
      parar()
      void chamar('panel', { open: false })
    }
  }, [])

  // O que a lixeira apaga na aba atual: só o que está na tela agora.
  const apagaveis =
    aba === 'claude' ? avisos.map((id) => () => chamar('dismiss', { id }))
    : aba === 'arquivos' ? arquivos.map((a) => () => chamar('shelf_remove', { path: a.path }))
    : aba === 'copiados' ? textos.map((text) => () => chamar('copies_remove', { text }))
    : []

  return (
    <div
      className={`ilha aberta painel${soltar ? ' soltar' : ''}${fechando ? ' fechando' : ''}`}
      onKeyDown={(e) => e.key === 'Escape' && fechar()}
      onAnimationEnd={(e) => e.animationName === 'fechar' && fecharJa()}
    >
      <nav ref={nav}>
        {barra && <span className="barra" style={barra} />}
        {(Object.keys(SISTEMAS) as Aba[]).map((a) => (
          <button key={a} aria-current={a === aba ? 'page' : undefined} onClick={() => (setApagando(undefined), setAba(a))}>{SISTEMAS[a]}</button>
        ))}
        <span className="fim">
          {apagaveis.length > 0 && !apagando && (
            <button aria-label="Apagar tudo desta aba" title="Apagar tudo" onClick={() => setApagando(() => () => apagaveis.forEach((apagar) => void apagar()))}>
              <Lixeira />
            </button>
          )}
          <button aria-label="Fechar" onClick={fechar}>✕</button>
        </span>
      </nav>
      <div className="corpo" key={aba}>
        {apagando ? (
          <p className="vazio" role="status">
            Apagado. <button className="link" onClick={() => ((desfez.current = true), setApagando(undefined))}>Desfazer</button>
          </p>
        ) : aba === 'claude' ? claude : aba === 'arquivos' ? <Arquivos arquivos={arquivos} /> : aba === 'copiados' ? <Copiados textos={textos} /> : <Ajustes />}
      </div>
    </div>
  )
}
