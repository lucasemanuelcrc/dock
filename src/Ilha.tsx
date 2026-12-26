import { useEffect, useRef, useState } from 'react'
import Deslizar from './Deslizar'
import Painel, { type Aba } from './Painel'
import { aoArrastar, aoPedirPainel, chamar, ouvir, type Cartao, type Pergunta } from './ponte'

const resumo = { pergunta: 'fez uma pergunta', permissao: 'pede permissão', terminou: 'terminou', esperando: 'espera você no Claude' }
const pede = (c: Cartao) => c.kind === 'pergunta' || c.kind === 'permissao'
const sinal = (c: Cartao) => (c.kind === 'terminou' ? 'sinal ok' : 'sinal')

const ha = (at: number) => {
  const min = Math.floor((Date.now() - at) / 60000)
  return min < 1 ? 'agora' : min < 60 ? `há ${min} min` : `há ${Math.floor(min / 60)} h`
}

export default function Ilha() {
  const [cartoes, setCartoes] = useState<Cartao[]>([])
  const [escolhido, setEscolhido] = useState<number>()
  const [aba, setAba] = useState<Aba>()
  const [soltar, setSoltar] = useState(false)
  // Pedidos que chegam com o painel aberto passam na frente dele.
  const abertoEm = useRef(0)
  const ultimo = useRef(0)
  const abrir = (a: Aba) => {
    abertoEm.current = ultimo.current
    setAba(a)
  }
  // Na posição móvel a pílula é arrastada; só abre se não saiu do lugar.
  const arrasto = useRef<Promise<unknown>>(undefined)
  const arrastavel = (abre: () => void) => ({
    onPointerDown: (e: React.PointerEvent) => {
      if (e.button === 0) arrasto.current = chamar('drag')
    },
    onClick: async () => {
      const moveu = await arrasto.current
      arrasto.current = undefined
      if (!moveu) abre()
    },
  })
  // Clicar num aviso leva ao Claude; sem o app aberto, mostra a lista.
  const irAoClaude = async (c: Cartao) => {
    if ((await chamar('open_claude')) !== true) return abrir('claude')
    setAba(undefined)
    void chamar('dismiss', { id: c.id })
  }
  const [recente, setRecente] = useState<number>()
  const caixa = useRef<HTMLDivElement>(null)
  const maior = useRef(0)

  useEffect(() => ouvir(setCartoes), [])

  // Aviso novo aparece por alguns segundos e depois recolhe.
  const aviso = [...cartoes].reverse().find((c) => !pede(c))
  useEffect(() => {
    if (!aviso || aviso.id <= maior.current) return
    maior.current = aviso.id
    setRecente(aviso.id)
    const t = setTimeout(() => setRecente(undefined), 8000)
    return () => clearTimeout(t)
  }, [aviso?.id])

  // Abrir o programa de novo, ou clicar no ícone perto do relógio, abre o painel.
  useEffect(() => aoPedirPainel(() => abrir('arquivos')), [])
  useEffect(() => aoArrastar(() => (abrir('arquivos'), setSoltar(true)), () => setSoltar(false)), [])
  ultimo.current = Math.max(ultimo.current, ...cartoes.map((c) => c.id))

  useEffect(() => {
    const el = caixa.current!
    const medir = () => chamar('fit', { width: el.offsetWidth, height: el.offsetHeight })
    const o = new ResizeObserver(medir)
    o.observe(el)
    return () => o.disconnect()
  }, [])

  const pedidos = cartoes.filter(pede)
  const atual = pedidos.find((c) => c.id === escolhido) ?? pedidos[0]
  const novo = cartoes.find((c) => c.id === recente)

  const dispensar = (id: number) => void chamar('dismiss', { id })
  const linha = (c: Cartao) => (
    <button className="linha" onClick={() => (pede(c) ? (setEscolhido(c.id), setAba(undefined)) : void irAoClaude(c))}>
      <i className={sinal(c)} />
      <b>{c.project}</b>
      <span>· {resumo[c.kind]}</span>
      <em>{pede(c) ? 'ver' : ha(c.at)}</em>
    </button>
  )
  const historico = (
    <div className="rolagem">
      {/* Pedido esperando resposta não se apaga: só os avisos. */}
      {[...cartoes].reverse().map((c) =>
        pede(c) ? <div key={c.id}>{linha(c)}</div> : <Deslizar key={c.id} rotulo={`Apagar o aviso de ${c.project}`} apagar={() => dispensar(c.id)}>{linha(c)}</Deslizar>,
      )}
      {!cartoes.length && <p className="vazio">Nenhum aviso. Perguntas e permissões aparecem aqui sozinhas. Na primeira vez, ligue o Dock ao Claude em Ajustes.</p>}
    </div>
  )

  let conteudo
  if (atual && (!aba || atual.id > abertoEm.current)) {
    conteudo = <Pedido key={atual.id} c={atual} outros={cartoes.length - 1} verLista={() => abrir('claude')} />
  } else if (aba) {
    conteudo = <Painel key="painel" soltar={soltar} aba={aba} setAba={setAba} fechar={() => setAba(undefined)} claude={historico} avisos={cartoes.filter((c) => !pede(c)).map((c) => c.id)} />
  } else if (novo) {
    conteudo = (
      <div className="ilha pilula aviso" key={novo.id}>
        <button {...arrastavel(() => void irAoClaude(novo))}>
          <i className={sinal(novo)} />
          <b>{novo.project}</b>
          <span>{resumo[novo.kind]}</span>
        </button>
        <button className="tirar" aria-label="Dispensar o aviso" onClick={() => (setRecente(undefined), dispensar(novo.id))}>✕</button>
      </div>
    )
  } else {
    conteudo = (
      <button className="ilha pilula parada" key="parada" aria-label={`Abrir o Dock, ${cartoes.length} avisos`} {...arrastavel(() => abrir(cartoes.length ? 'claude' : 'arquivos'))}>
        <i className={cartoes.some((c) => c.kind !== 'terminou') ? 'traco pede' : cartoes.length ? 'traco ok' : 'traco'} />
      </button>
    )
  }

  return <div className="caixa" ref={caixa}>{conteudo}</div>
}

function Pedido({ c, outros, verLista }: { c: Cartao; outros: number; verLista: () => void }) {
  // Os botões só valem após um instante, para não pegar um clique que já vinha a caminho.
  const [armado, setArmado] = useState(false)
  useEffect(() => {
    const t = setTimeout(() => setArmado(true), 600)
    return () => clearTimeout(t)
  }, [])

  return (
    <div className="ilha aberta pede" role="dialog" aria-label={`${c.project} ${resumo[c.kind]}`}>
      <div className="de">
        <i className="sinal" />
        <b>{c.project}</b>
        <span>{c.title && `“${c.title}”`}</span>
        {outros > 0 ? <button className="fim" onClick={verLista}>+{outros}</button> : <span className="fim">{c.tool === 'AskUserQuestion' ? 'pergunta' : c.tool}</span>}
      </div>
      {c.kind === 'pergunta' ? <Perguntas c={c} armado={armado} /> : <Permissao c={c} armado={armado} />}
      <i className="prazo" />
    </div>
  )
}

function Permissao({ c, armado }: { c: Cartao; armado: boolean }) {
  const e = c.input ?? {}
  return (
    <>
      <h2>{e.command ? 'Quer rodar este comando' : `Quer usar ${c.tool}`}</h2>
      {/* Tudo o que será executado aparece; o que não couber rola. */}
      <pre tabIndex={0}>{e.command ?? JSON.stringify(e, null, 2)}</pre>
      <p className="pasta">em {c.cwd}</p>
      <div className="botoes">
        <button className="btn solto" onClick={() => chamar('release', { id: c.id })}>Responder no app</button>
        <button className="btn" disabled={!armado} onClick={() => chamar('decide', { id: c.id, allow: false })}>Negar</button>
        <button className="btn forte" disabled={!armado} onClick={() => chamar('decide', { id: c.id, allow: true })}>Permitir</button>
      </div>
    </>
  )
}

function Perguntas({ c, armado }: { c: Cartao; armado: boolean }) {
  const perguntas: Pergunta[] = c.input?.questions ?? []
  const [marcadas, setMarcadas] = useState<Record<number, string[]>>({})
  const [outro, setOutro] = useState<Record<number, string | undefined>>({})

  const resposta = (i: number) => [...(marcadas[i] ?? []), outro[i]?.trim()].filter(Boolean).join(', ')
  const completo = perguntas.every((_, i) => resposta(i))

  function marcar(i: number, rotulo: string, multi?: boolean) {
    const atual = marcadas[i] ?? []
    setMarcadas({ ...marcadas, [i]: !multi ? [rotulo] : atual.includes(rotulo) ? atual.filter((r) => r !== rotulo) : [...atual, rotulo] })
    if (!multi) setOutro({ ...outro, [i]: undefined })
  }

  function abrirOutro(i: number, multi?: boolean) {
    chamar('typing', { on: true })
    setOutro({ ...outro, [i]: outro[i] ?? '' })
    if (!multi) setMarcadas({ ...marcadas, [i]: [] })
  }

  useEffect(() => () => void chamar('typing', { on: false }), [])

  return (
    <>
      <div className="rolagem">
        {perguntas.map((p, i) => (
          <fieldset key={i}>
            <legend>{p.question}</legend>
            {p.options.map((o) => (
              <button key={o.label} className="op" aria-pressed={(marcadas[i] ?? []).includes(o.label)} onClick={() => marcar(i, o.label, p.multiSelect)}>
                <b>{o.label}</b>
                <span>{o.description}</span>
              </button>
            ))}
            {outro[i] === undefined ? (
              <button className="op" onClick={() => abrirOutro(i, p.multiSelect)}>
                <b>Outro…</b>
                <span>Escrever a resposta</span>
              </button>
            ) : (
              <input className="op" autoFocus aria-label={`Outra resposta: ${p.question}`} value={outro[i]} onChange={(ev) => setOutro({ ...outro, [i]: ev.target.value })} />
            )}
          </fieldset>
        ))}
      </div>
      <div className="botoes">
        <button className="btn solto" onClick={() => chamar('release', { id: c.id })}>Responder no app</button>
        <button
          className="btn forte"
          disabled={!armado || !completo}
          onClick={() => chamar('answer', { id: c.id, answers: Object.fromEntries(perguntas.map((p, i) => [p.question, resposta(i)])) })}
        >
          Responder
        </button>
      </div>
    </>
  )
}
