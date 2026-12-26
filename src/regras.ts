// Regras puras dos três sistemas, iguais às deles.

export type Item = { id: string; texto: string; area?: string; prazo?: number | null; fim?: number | null; arquivado?: boolean; apagado?: boolean }

/** Stash: o que vence hoje, mais o que passou da data e não foi concluído. */
export function vencendo(itens: Item[], agora = new Date()) {
  const inicio = new Date(agora.getFullYear(), agora.getMonth(), agora.getDate()).getTime()
  const fimDoDia = new Date(agora.getFullYear(), agora.getMonth(), agora.getDate() + 1).getTime()
  return itens
    .filter((i) => i.prazo && i.prazo < fimDoDia && !i.arquivado && !i.apagado)
    .map((i) => ({ ...i, atrasado: (i.fim ?? i.prazo!) < inicio }))
    .sort((a, b) => a.prazo! - b.prazo!)
}

export type Fixo = { id: string; name: string; cents: number; day: number; paused_at: string | null; yearly_month?: number | null }
export type Lancado = { recurring_id: string; month: string }

/** Wallet: cobranças dos próximos `dias` (mesma regra de "Cobranças chegando"). `hoje` é AAAA-MM-DD. */
export function cobrancas(fixos: Fixo[], lancados: Lancado[], hoje: string, dias = 5) {
  const [ano, mes] = hoje.split('-').map(Number)
  const meses = [0, 1].map((n) => new Date(Date.UTC(ano, mes - 1 + n, 1)).toISOString().slice(0, 7))
  return fixos
    .filter((f) => !f.paused_at)
    .flatMap((f) =>
      meses
        .filter((m) => !f.yearly_month || f.yearly_month === Number(m.slice(5)))
        .filter((m) => !lancados.some((l) => l.recurring_id === f.id && l.month.startsWith(m)))
        .map((m) => {
          const ultimo = new Date(Date.UTC(Number(m.slice(0, 4)), Number(m.slice(5)), 0)).getUTCDate()
          const data = `${m}-${String(Math.min(f.day, ultimo)).padStart(2, '0')}`
          return { id: f.id, nome: f.name, cents: f.cents, data, em: (Date.parse(data) - Date.parse(hoje)) / 864e5 }
        }),
    )
    .filter((c) => c.em > 0 && c.em <= dias)
    .sort((a, b) => a.data.localeCompare(b.data))
}

export type Trilha = { id: string; name: string; last_step_id: string | null; touched_at: string }
export type Passo = { id: string; trail_id: string; position: number; title: string; done_at: string | null }

/** stack_: nas trilhas mexidas por último, onde parou e qual o próximo passo. */
export function caminhos(trilhas: Trilha[], passos: Passo[], quantas = 3) {
  return [...trilhas]
    .sort((a, b) => b.touched_at.localeCompare(a.touched_at))
    .map((t) => {
      const dela = passos.filter((p) => p.trail_id === t.id).sort((a, b) => a.position - b.position)
      return {
        id: t.id,
        nome: t.name,
        parei: dela.find((p) => p.id === t.last_step_id)?.title,
        proximo: dela.find((p) => !p.done_at)?.title,
        feitos: dela.filter((p) => p.done_at).length,
        total: dela.length,
      }
    })
    .filter((t) => t.proximo)
    .slice(0, quantas)
}
