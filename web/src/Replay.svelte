<script lang="ts">
  import { onMount } from 'svelte'
  import Board from './Board.svelte'
  import Hand from './Hand.svelte'
  import { room } from './room.svelte'
  import { api, post, type Replay } from './types'
  let { hash }: { hash: string } = $props()

  let replay = $state.raw<Replay | null>(null)
  let at = $state(0)
  let error = $state('')
  const show = (r: Promise<Replay>) => {
    error = ''
    r.then((x) => ((replay = x), (at = 0)), (e) => (error = e.message))
  }
  onMount(() => {
    // "#/replay?room" is the game just played; other parameters re-run a simulated game.
    const query = hash.split('?')[1]
    if (query === 'room') {
      if (room.seat) show(api(`/api/rooms/${room.seat.code}/replay?token=${room.seat.token}`))
      else error = 'You have left that game. Open a saved game file instead.'
    } else if (query) show(api(`/api/replay?${query}`))
  })
  const open = async (file: File | undefined) => {
    if (!file) return
    try {
      show(api('/api/replay', post(JSON.parse(await file.text()))))
    } catch {
      error = "That file isn't a saved Hanabi game."
    }
  }
  const frame = $derived(replay?.frames[at])
  const last = $derived((replay?.frames.length ?? 1) - 1)
  const step = (d: number) => (at = Math.max(0, Math.min(last, at + d)))
  const saved = $derived(replay && `data:application/json,${encodeURIComponent(JSON.stringify(replay.record))}`)
  const keys = (e: KeyboardEvent) => {
    if (e.target instanceof HTMLInputElement) return
    if (e.key === 'ArrowRight') step(1)
    if (e.key === 'ArrowLeft') step(-1)
  }
</script>

<svelte:window onkeydown={keys} />
<h1>Replay</h1>
{#if error}<p class="error" role="alert">{error}</p>{/if}
{#if replay && frame}
  <div class="row controls">
    <button onclick={() => step(-1)} disabled={at === 0}>Back</button>
    <button onclick={() => step(1)} disabled={at === last}>Next</button>
    <input type="range" min="0" max={last} bind:value={at} aria-label="Move" />
    <span>Move {at} of {last}</span>
    <a href={saved} download="hanabi-game.json">Save game file</a>
  </div>
  <div class="move"><b>{frame.text}</b><div class="soft">{frame.reason}</div></div>
  <Board table={frame.table} />
  <div class="hands">
  {#each frame.hands as hand, p (p)}
    <section class={{ turn: frame.event?.player === p }}>
      <h2>{replay.record.names[p]}</h2>
      <Hand {hand} variant={frame.table.config.variant} aids touched={frame.event?.type === 'clue' && frame.event.target === p ? frame.event.touched : []} />
    </section>
  {/each}
  </div>
{:else if !error}
  <p>Step through a finished game with every hand visible and the bots' reasons.</p>
{/if}
<label class="file">Open a saved game file<br /><input type="file" accept=".json,application/json" onchange={(e) => open(e.currentTarget.files?.[0])} /></label>

<style>
  .controls { margin-bottom: 0.75rem; }
  input[type='range'] { flex: 1 1 10rem; max-width: 24rem; }
  .hands { display: flex; flex-wrap: wrap; gap: 0 1.5rem; }
  .move { min-height: 3.5rem; }
  section { padding: 0.6rem 0 0.6rem 0.75rem; border-left: 4px solid transparent; }
  .turn { border-color: var(--blue); }
  .file { display: block; margin-top: 1.5rem; }
</style>
