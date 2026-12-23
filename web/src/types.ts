// Mirrors src/protocol.rs, src/game.rs and src/sim.rs.
export type Variant = 'standard' | 'wild' | 'wild_short' | 'plain' | 'plain_short'
export type Card = { color: number; rank: number }
export type Clue = { color: number } | { rank: number }
export type Action =
  | { type: 'play'; slot: number }
  | { type: 'discard'; slot: number }
  | { type: 'clue'; target: number; clue: Clue }
export type GameEvent =
  | { type: 'play'; player: number; slot: number; id: number; card: Card; success: boolean }
  | { type: 'discard'; player: number; slot: number; id: number; card: Card }
  | { type: 'clue'; player: number; target: number; clue: Clue; touched: number[] }
export type Held = { id: number; card: Card | null; mask: number; marks: Clue[] }
export type Table = {
  config: { players: number; variant: Variant; keep_score_on_strikeout: boolean }
  stacks: number[]
  discards: number[]
  clues: number
  strikes: number
  deck: number
  turn: number
  final_turns: number | null
  over: boolean
}
export type Options = {
  players: number
  bots: number
  variant: Variant
  strategy: string
  keep_score_on_strikeout: boolean
  memory_aids: boolean
  practice: boolean
  calculator: boolean
}
export type RoomState = {
  code: string
  options: Options
  phase: 'lobby' | 'playing' | 'finished'
  seats: { name: string | null; bot: boolean; connected: boolean }[]
  me: number
  view: { me: number; table: Table; hands: Held[][] } | null
  log: { event: GameEvent; text: string; reason: string | null }[]
  advice: { hand: number[]; clues: [number, Clue][]; value: number; modulus: number; suggestion: string } | null
  ended_early: boolean
}
export type Frame = { table: Table; hands: Held[][]; event: GameEvent | null; reason: string; text: string }
export type Replay = { record: { names: string[] }; frames: Frame[] }
export type Strategy = { id: string; name: string; summary: string; rules: string }
export type SimResult = {
  strategy: string
  players: number
  variant: Variant
  games: number
  seed: number
  max_score: number
  mean: number
  stderr: number
  mean_played: number
  perfect: number
  strikeout: number
  histogram: number[]
}

export const COLORS = ['Red', 'White', 'Blue', 'Green', 'Yellow', 'Rainbow']
/** Shown next to every colour, so suits never depend on colour alone. Same as the terminal. */
export const LETTERS = ['R', 'W', 'B', 'G', 'Y', 'M']
export const VARIANTS: [Variant, string][] = [
  ['standard', 'Five suits'],
  ['wild', 'Rainbow, touched by every colour (10 cards)'],
  ['wild_short', 'Rainbow, touched by every colour (5 cards)'],
  ['plain', 'Rainbow as a sixth colour (10 cards)'],
  ['plain_short', 'Rainbow as a sixth colour (5 cards)'],
]

export const suits = (v: Variant) => (v === 'standard' ? 5 : 6)
export const isWild = (v: Variant) => v.startsWith('wild')
export const clueName = (c: Clue) => ('color' in c ? COLORS[c.color] : String(c.rank))
export const touches = (v: Variant, clue: Clue, card: Card) =>
  'rank' in clue ? card.rank === clue.rank : card.color === clue.color || (isWild(v) && card.color === 5)
export const score = (t: Table) =>
  t.strikes >= 3 && !t.config.keep_score_on_strikeout ? 0 : t.stacks.reduce((a, b) => a + b, 0)

export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const r = await fetch(path, init)
  const text = await r.text()
  if (!r.ok) throw new Error(text || `The server answered ${r.status}`)
  return (text ? JSON.parse(text) : undefined) as T
}
export const post = (body: unknown): RequestInit => ({
  method: 'POST',
  headers: { 'content-type': 'application/json' },
  body: JSON.stringify(body),
})
