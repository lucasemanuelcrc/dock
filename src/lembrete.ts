import { useEffect, useState } from 'react'
import { quandoCai, reais, useLogado, EXEMPLO, type Aba } from './Painel'
import { hojeSP, lerStash, lerWallet } from './prumo'

/** Uma vez por dia e por sistema, a ilha chama com a cor de quem tem algo para hoje ou amanhã. */
export function useLembrete() {
  const logado = useLogado()
  const [lembrete, setLembrete] = useState<{ aba: Aba; texto: string }>()

  useEffect(() => {
    if (!logado || EXEMPLO) return
    let some: number | undefined
    async function olhar() {
      const novo = async (aba: Aba, texto: () => Promise<string | undefined>) => {
        const marca = `lembrado-${aba}`
        if (localStorage.getItem(marca) === hojeSP()) return false
        const t = await texto().catch(() => undefined)
        if (!t) return false
        localStorage.setItem(marca, hojeSP())
        setLembrete({ aba, texto: t })
        some = window.setTimeout(() => setLembrete(undefined), 10000)
        return true
      }
      if (await novo('stash', async () => {
        const n = (await lerStash()).filter((i) => !i.atrasado).length
        return n ? `${n === 1 ? '1 coisa vence' : `${n} coisas vencem`} hoje` : undefined
      })) return
      await novo('wallet', async () => {
        const c = (await lerWallet())[0]
        return c && c.em <= 1 ? `${c.nome} ${quandoCai(c.em)} · ${reais(c.cents)}` : undefined
      })
    }
    void olhar()
    const cada = window.setInterval(olhar, 15 * 60 * 1000)
    return () => (clearInterval(cada), clearTimeout(some))
  }, [logado])

  return lembrete
}
