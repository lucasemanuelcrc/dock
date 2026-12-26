import assert from 'node:assert/strict'
import { test } from 'node:test'
import { caminhos, cobrancas, vencendo } from '../src/regras.ts'

test('Stash: hoje e atrasados, sem arquivados nem futuros', () => {
  const agora = new Date(2026, 11, 26, 12)
  const d = (dia: number) => new Date(2026, 11, dia, 9).getTime()
  const r = vencendo(
    [
      { id: '1', texto: 'hoje', prazo: d(26) },
      { id: '2', texto: 'ontem', prazo: d(25) },
      { id: '3', texto: 'amanhã', prazo: d(27) },
      { id: '4', texto: 'feito', prazo: d(26), arquivado: true },
      { id: '5', texto: 'sem data' },
    ],
    agora,
  )
  assert.deepEqual(r.map((i) => [i.texto, i.atrasado]), [['ontem', true], ['hoje', false]])
})

test('Wallet: próximos 5 dias, virando o mês, sem pausadas nem lançadas', () => {
  const f = (id: string, day: number, extra = {}) => ({ id, name: id, cents: 100, day, paused_at: null, ...extra })
  const r = cobrancas(
    [f('a', 31), f('b', 2), f('c', 30, { paused_at: 'x' }), f('d', 29), f('e', 28, { yearly_month: 3 })],
    [{ recurring_id: 'd', month: '2026-12-01' }],
    '2026-12-28',
  )
  assert.deepEqual(r.map((c) => [c.id, c.data, c.em]), [['a', '2026-12-31', 3], ['b', '2027-01-02', 5]])
})

test('stack_: trilha mais recente primeiro, sem as concluídas', () => {
  const t = (id: string, touched_at: string, last_step_id: string | null = null) => ({ id, name: id, touched_at, last_step_id })
  const p = (id: string, trail_id: string, position: number, done_at: string | null = null) => ({ id, trail_id, position, title: id, done_at })
  const r = caminhos([t('velha', '2026-01-01'), t('nova', '2026-02-01', 'p1'), t('pronta', '2026-03-01')], [p('p2', 'nova', 1), p('p1', 'nova', 0, 'x'), p('v', 'velha', 0), p('f', 'pronta', 0, 'x')])
  assert.deepEqual(r.map((c) => [c.nome, c.parei, c.proximo]), [['nova', 'p1', 'p2'], ['velha', undefined, 'v']])
})
