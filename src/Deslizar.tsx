import { useRef, useState, type ReactNode } from 'react'

export const Lixeira = () => (
  <svg viewBox="0 0 24 24" aria-hidden="true">
    <path d="M4 7h16M10 11v6M14 11v6M6 7l1 13h10l1-13M9 7V4h6v3" />
  </svg>
)

/** Linha que se apaga arrastando para o lado ou pelo ✕. */
export default function Deslizar({ apagar, rotulo, children }: { apagar: () => void; rotulo: string; children: ReactNode }) {
  const [x, setX] = useState(0)
  const inicio = useRef<number>(undefined)
  const arrastou = useRef(false)
  const [saindo, setSaindo] = useState(false)

  const soltar = () => {
    inicio.current = undefined
    if (Math.abs(x) > 90) setSaindo(true)
    else setX(0)
  }

  return (
    <div className={`deslizar${x ? ' indo' : ''}${saindo ? ' saindo' : ''}`} onAnimationEnd={(e) => e.animationName === 'recolher' && apagar()}>
      <span className={x > 0 ? 'fundo esquerda' : 'fundo'}><Lixeira /></span>
      <div
        className="frente"
        style={{ transform: `translateX(${x}px)` }}
        onPointerDown={(e) => {
          inicio.current = e.clientX
          arrastou.current = false
        }}
        onPointerMove={(e) => {
          if (inicio.current === undefined || e.buttons !== 1) return
          const dx = e.clientX - inicio.current
          if (!arrastou.current && Math.abs(dx) < 8) return
          if (!arrastou.current) e.currentTarget.setPointerCapture(e.pointerId)
          arrastou.current = true
          setX(dx)
        }}
        onPointerUp={soltar}
        onPointerCancel={() => ((inicio.current = undefined), setX(0))}
        // Depois de arrastar, o clique que sobra não abre nada.
        onClickCapture={(e) => arrastou.current && (e.stopPropagation(), (arrastou.current = false))}
      >
        {children}
        <button className="tirar" aria-label={rotulo} onClick={() => setSaindo(true)}>✕</button>
      </div>
    </div>
  )
}
