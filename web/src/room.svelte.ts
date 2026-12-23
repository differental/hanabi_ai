import type { Action, Options, RoomState } from './types'

type Seat = { code: string; token: string }
type Outgoing =
  | { type: 'create'; name: string; options: Options }
  | { type: 'join'; code: string; name: string }
  | ({ type: 'resume' } & Seat)
  | { type: 'act'; action: Action }
  | { type: 'remove'; seat: number }
  | { type: 'start' | 'end' | 'leave' }

const KEY = 'hanabi-seat'
const read = (s: Storage): Seat | null => JSON.parse(s.getItem(KEY) ?? 'null')

/** The connection to one room. The seat is kept per tab, so two tabs can be two players. */
class Room {
  state = $state.raw<RoomState | null>(null)
  error = $state('')
  online = $state(true)
  seat = $state.raw<Seat | null>(read(sessionStorage))
  /** Last seat used in this browser, offered on the start page. */
  previous = $state.raw<Seat | null>(read(localStorage))
  #ws: WebSocket | null = null

  constructor() {
    if (this.seat) this.#connect()
  }

  #connect(first?: Outgoing) {
    const ws = new WebSocket(`${location.protocol === 'https:' ? 'wss' : 'ws'}://${location.host}/ws`)
    this.#ws = ws
    ws.onopen = () => {
      this.online = true
      const hello = first ?? (this.seat && { type: 'resume' as const, ...this.seat })
      if (hello) ws.send(JSON.stringify(hello))
    }
    ws.onmessage = (e) => {
      const m = JSON.parse(e.data)
      if (m.type === 'state') {
        this.state = m.state
        this.error = ''
      } else if (m.type === 'joined') {
        this.seat = this.previous = { code: m.code, token: m.token }
        sessionStorage.setItem(KEY, JSON.stringify(this.seat))
        localStorage.setItem(KEY, JSON.stringify(this.seat))
      } else if (m.type === 'error') this.error = m.message
      else if (m.type === 'gone') this.#forget(m.message)
    }
    ws.onclose = () => {
      if (this.#ws !== ws) return
      this.#ws = null
      this.online = false
      if (this.seat) setTimeout(() => this.seat && !this.#ws && this.#connect(), 1500)
      else if (first) this.error = "Can't reach the server. Check that it is still running."
    }
  }

  #forget(message = '') {
    if (this.previous?.token === this.seat?.token) {
      localStorage.removeItem(KEY)
      this.previous = null
    }
    sessionStorage.removeItem(KEY)
    this.seat = null
    this.state = null
    this.error = message
  }

  send(m: Outgoing) {
    this.error = ''
    if (this.#ws?.readyState === WebSocket.OPEN) this.#ws.send(JSON.stringify(m))
    else if (m.type === 'create' || m.type === 'join') this.#connect(m)
    else this.error = 'Not connected. Trying to reconnect…'
  }
  resume(seat: Seat) {
    this.seat = seat
    this.#connect()
  }
  leave() {
    this.send({ type: 'leave' })
    this.#forget()
  }
}

export const room = new Room()
