import { useEffect, useState } from 'react'
import { invoke, isTauri } from '@tauri-apps/api/core'

type Estado = { ligado: boolean; arquivo: string; hook: string }

/** Ligar o Dock ao Claude Code: mostra o que muda e só grava com a confirmação. */
export default function Conexao() {
  const [estado, setEstado] = useState<Estado>()
  const [conferindo, setConferindo] = useState(false)
  const [erro, setErro] = useState('')
  const pedir = (comando: string, args?: Record<string, unknown>) => {
    if (!isTauri()) return
    invoke<Estado>(comando, args).then(
      (e) => (setEstado(e), setErro(''), setConferindo(false)),
      (e) => setErro(String(e)),
    )
  }
  useEffect(() => pedir('connection'), [])

  return (
    <div className="conexao">
      <p>{estado?.ligado ? 'Ligado ao Claude Code.' : 'O Claude Code ainda não avisa o Dock.'}</p>
      {erro && <p className="dica" role="alert">{erro}</p>}
      {estado && !conferindo && (
        <button className="chip" onClick={() => setConferindo(true)}>{estado.ligado ? 'Desconectar do Claude' : 'Conectar ao Claude'}</button>
      )}
      {estado && conferindo && (
        <>
          <p className="dica">{estado.ligado ? 'Vai tirar os ganchos do Dock de:' : 'Vai adicionar 3 ganchos (pedido de permissão, fim da resposta e envio de mensagem) em:'}</p>
          <pre>{estado.ligado ? estado.arquivo : `${estado.arquivo}\n\nchamando ${estado.hook}`}</pre>
          <p className="dica">Seus outros ganchos ficam como estão. O arquivo original é guardado como settings.json.antes-do-dock.</p>
          <p className="areas">
            <button className="chip" onClick={() => pedir('set_connection', { on: !estado.ligado })}>Confirmar</button>
            <button className="chip" onClick={() => setConferindo(false)}>Cancelar</button>
          </p>
        </>
      )}
    </div>
  )
}
