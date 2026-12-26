export function entender(texto: string, aprendido: Record<string, string>): { area: string | null; certeza: boolean }
export function limpar(texto: string): string
export function quando(texto: string, agora?: Date): { inicio: number; fim: number | null } | null
export const PALPITES: Record<string, string>
