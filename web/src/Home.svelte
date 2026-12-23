<script lang="ts">
  import Rules from './Rules.svelte'
  import { room } from './room.svelte'
  import { VARIANTS, type Options, type Strategy } from './types'
  let { strategies, invite }: { strategies: Strategy[]; invite: string } = $props()

  let name = $state(localStorage.getItem('hanabi-name') ?? '')
  // svelte-ignore state_referenced_locally
  let code = $state(invite)
  let o = $state<Options>({
    players: 3, bots: 2, variant: 'standard', strategy: 'conventions', keep_score_on_strikeout: false,
    memory_aids: true, practice: false, calculator: true,
  })
  const chosen = $derived(strategies.find((s) => s.id === o.strategy))
  const people = $derived(o.players - o.bots)
  const remember = () => localStorage.setItem('hanabi-name', name)
</script>

{#if room.error}<p class="error" role="alert">{room.error}</p>{/if}
{#if room.previous && !room.seat}
  {const seat = $derived(room.previous)}
  <p><button onclick={() => room.resume(seat)}>Return to game {seat.code}</button></p>
{/if}
<label class="name">Your name <input bind:value={name} maxlength="24" autocomplete="nickname" /></label>

<div class="cols">
  <form onsubmit={(e) => { e.preventDefault(); remember(); room.send({ type: 'create', name, options: $state.snapshot(o) }) }}>
    <h1>New game</h1>
    <label>Players
      <select bind:value={o.players} onchange={() => (o.bots = Math.min(o.bots, o.players - 1))}>{#each [2, 3, 4, 5] as n (n)}<option value={n}>{n}</option>{/each}</select>
    </label>
    <label>Bots among them <select bind:value={o.bots}>{#each { length: o.players } as _, n (n)}<option value={n}>{n}</option>{/each}</select></label>
    <label>Cards <select bind:value={o.variant}>{#each VARIANTS as [v, text] (v)}<option value={v}>{text}</option>{/each}</select></label>
    <label>Table strategy <select bind:value={o.strategy}>{#each strategies as s (s.id)}<option value={s.id}>{s.name}</option>{/each}</select></label>
    <p class="small soft">{chosen?.summary} All bots use it, and people should follow it too.</p>
    <label class="check"><input type="checkbox" bind:checked={o.memory_aids} /><span>Memory aids<small>Show clue marks, what each card can still be, and all past moves</small></span></label>
    <label class="check"><input type="checkbox" bind:checked={o.keep_score_on_strikeout} /><span>Keep points after the third mistake<small>The official rule scores 0</small></span></label>
    <label class="check"><input type="checkbox" bind:checked={o.practice} /><span>Practice mode<small>Show why bots made each move, which can reveal hidden information</small></span></label>
    {#if o.strategy === 'hat'}
      <label class="check"><input type="checkbox" bind:checked={o.calculator} /><span>Calculator<small>Work out the clue numbers, using only what each player can see</small></span></label>
    {/if}
    <button class="main" disabled={!name.trim()}>{people > 1 ? `Create game for ${people} people` : 'Create game'}</button>
  </form>

  <form onsubmit={(e) => { e.preventDefault(); remember(); room.send({ type: 'join', code, name }) }}>
    <h1>Join a game</h1>
    <label>Room code <input bind:value={code} maxlength="4" autocapitalize="characters" autocomplete="off" style="text-transform: uppercase" /></label>
    <button class="main" disabled={!name.trim() || code.trim().length !== 4}>Join</button>
  </form>
</div>

<details><summary>Rules of the {chosen?.name} strategy</summary><Rules strategy={chosen} /></details>

<style>
  .name { display: block; max-width: 24rem; margin-bottom: 1.5rem; }
  .cols { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 18rem), 24rem)); gap: 2rem 3rem; margin-bottom: 1.5rem; }
  form { display: flex; flex-direction: column; gap: 0.7rem; }
  form > button { align-self: flex-start; }
  h1, form p { margin: 0; }
  .check { display: flex; gap: 0.6rem; align-items: baseline; }
  .check small { display: block; color: var(--soft); font-size: 0.875rem; }
</style>
