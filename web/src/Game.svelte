<script lang="ts">
  import Board from './Board.svelte'
  import Hand from './Hand.svelte'
  import Rules from './Rules.svelte'
  import { room } from './room.svelte'
  import { clueName, isWild, score, suits, touches, type Action, type Clue, type RoomState, type Strategy } from './types'
  let { state: s, strategies }: { state: RoomState; strategies: Strategy[] } = $props()

  let picked = $state<{ player: number; slot: number } | null>(null)
  let preview = $state<Clue | null>(null)
  let ending = $state(false)
  const view = $derived(s.view!)
  const t = $derived(view.table)
  const playing = $derived(s.phase === 'playing')
  const myTurn = $derived(playing && t.turn === s.me)
  const strategy = $derived(strategies.find((x) => x.id === s.options.strategy))
  const last = $derived(s.log.at(-1)?.event)
  const variant = $derived(t.config.variant)
  const names = $derived(s.seats.map((x) => x.name ?? ''))
  // Players in turn order after me, so the next to move is on top.
  const others = $derived(s.seats.map((_, i) => (s.me + 1 + i) % s.seats.length).slice(0, -1))

  // The calculator knows more about my cards than the clue marks alone.
  const mine = $derived(view.hands[s.me].map((h, i) => (s.advice ? { ...h, mask: s.advice.hand[i] } : h)))

  $effect(() => {
    void s
    picked = null
    preview = null
  })

  const cluesFor = (p: number): Clue[] => {
    const all: Clue[] = [1, 2, 3, 4, 5].map((rank) => ({ rank }))
    for (let color = 0; color < (isWild(variant) ? 5 : suits(variant)); color++) all.push({ color })
    return all.filter((c) => view.hands[p].some((h) => h.card && touches(variant, c, h.card)))
  }
  const touched = (p: number) => {
    const c = preview
    if (c && picked?.player === p) return view.hands[p].flatMap((h, i) => (h.card && touches(variant, c, h.card) ? [i] : []))
    return !picked && last?.type === 'clue' && last.target === p ? last.touched : []
  }
  const act = (action: Action) => room.send({ type: 'act', action })
  const pick = (player: number, slot: number) => {
    const same = picked?.player === player && (player !== s.me || picked.slot === slot)
    picked = same ? null : { player, slot }
    preview = null
  }
  const result = $derived(
    s.ended_early ? 'The host ended the game.' : t.strikes >= 3 ? 'Three mistakes were made.' : score(t) === suits(variant) * 5 ? 'Perfect game!' : 'Game over.',
  )
</script>

{#if !room.online}<p class="error" role="alert">Connection lost. Reconnecting…</p>{/if}
<div class="layout">
  <div>
    <Board table={t} />
    <p class="status" aria-live="polite">
      {#if s.phase === 'finished'}<b>{result} Final score {score(t)} of {suits(variant) * 5}.</b>
      {:else if myTurn}<b>Your turn.</b> Pick one of your cards to play or discard it, or a card in another hand to give a clue.
      {:else}Waiting for {names[t.turn]}.{/if}
      {#if room.error}<span class="error" role="alert"> {room.error}</span>{/if}
    </p>
    {#if s.phase === 'finished'}
      <div class="row">
        {#if s.me === 0}<button class="main" onclick={() => room.send({ type: 'start' })}>Play again</button>{/if}
        <a href="#/replay?room">Replay with bot reasons</a>
        <button onclick={() => room.leave()}>Leave</button>
      </div>
    {/if}

    <div class="hands">
    {#each others as p (p)}
      <section class={{ turn: playing && t.turn === p }}>
        <h2>{names[p]}{s.seats[p].connected ? '' : ' (disconnected)'}</h2>
        <Hand hand={view.hands[p]} {variant} aids={s.options.memory_aids} touched={touched(p)} onpick={myTurn ? (slot) => pick(p, slot) : undefined} />
        {#if myTurn && picked?.player === p}
          <div class="row actions">
            <span>Clue:</span>
            {#each cluesFor(p) as c (clueName(c))}
              <button disabled={t.clues === 0} onclick={() => act({ type: 'clue', target: p, clue: c })} onmouseenter={() => (preview = c)} onmouseleave={() => (preview = null)} onfocus={() => (preview = c)} onblur={() => (preview = null)}>{clueName(c)}</button>
            {/each}
            {#if t.clues === 0}<span class="error">No clue tokens left. Discard to earn one.</span>{/if}
          </div>
        {/if}
      </section>
    {/each}
    </div>

    <section class={{ turn: myTurn }}>
      <h2>You <span class="soft small">(newest card on the left{s.advice ? '; squares include what the calculator worked out' : ''})</span></h2>
      <Hand hand={mine} {variant} aids={s.options.memory_aids || !!s.advice} touched={touched(s.me)} selected={picked?.player === s.me ? picked.slot : null} onpick={myTurn ? (slot) => pick(s.me, slot) : undefined} />
      {#if myTurn && picked?.player === s.me}
        {const slot = $derived(picked.slot)}
        <div class="row actions">
          <button class="main" onclick={() => act({ type: 'play', slot })}>Play</button>
          <button disabled={t.clues === 8} onclick={() => act({ type: 'discard', slot })}>Discard</button>
          {#if t.clues === 8}<span class="soft small">You can't discard while all 8 clue tokens are available.</span>{/if}
        </div>
      {/if}
    </section>

    {#if s.advice && myTurn}
      <section>
        <h2>Calculator</h2>
          <p>Your clue must announce <b>{s.advice.value}</b> (of {s.advice.modulus}).
            {s.advice.clues.length ? 'Correct clues:' : 'No clue you can give now has that value, so play or discard.'}</p>
          <div class="row">
            {#each s.advice.clues as [p, c], i (i)}<button onclick={() => act({ type: 'clue', target: p, clue: c })}>{clueName(c)} to {names[p]}</button>{/each}
          </div>
          <p class="actions">A bot in your seat would say: {s.advice.suggestion}.</p>
      </section>
    {/if}
  </div>

  <aside>
    <h2>{s.options.memory_aids ? 'Moves, latest first' : 'Last move'}</h2>
    <ol>
      {#each s.log.toReversed() as l, i (s.log.length - i)}
        <li class={{ error: l.event.type === 'play' && !l.event.success }}>{l.text}{#if l.reason}<div class="soft small">{l.reason}</div>{/if}</li>
      {:else}<li class="soft">None yet</li>{/each}
    </ol>
    <details><summary>Table strategy: {strategy?.name}</summary><Rules {strategy} /></details>
    {#if playing && s.me === 0}
      {#if ending}
        <p>End the game for everyone?</p>
        <div class="row"><button onclick={() => { ending = false; room.send({ type: 'end' }) }}>End game</button><button onclick={() => (ending = false)}>Keep playing</button></div>
      {:else}<button onclick={() => (ending = true)}>End game</button>{/if}
    {/if}
  </aside>
</div>

<style>
  .layout { display: grid; grid-template-columns: minmax(0, 1fr) minmax(16rem, 24rem); gap: 1.5rem 2rem; }
  .status { margin: 0.75rem 0; }
  section { padding: 0.6rem 0 0.6rem 0.75rem; border-left: 4px solid transparent; }
  .turn { border-color: var(--blue); }
  .hands { display: flex; flex-wrap: wrap; gap: 0 1.5rem; }
  .hands .actions { max-width: 22rem; }
  .actions { margin: 0.6rem 0 0; }
  aside ol { list-style: none; padding: 0; margin: 0 0 0.75rem; max-height: 26rem; overflow-y: auto; border: 1px solid var(--line); }
  aside li { padding: 0.35rem 0.6rem; border-bottom: 1px solid var(--line); }
  @media (max-width: 55rem) { .layout { grid-template-columns: minmax(0, 1fr); } }
</style>
