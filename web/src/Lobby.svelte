<script lang="ts">
  import Rules from './Rules.svelte'
  import { room } from './room.svelte'
  import { VARIANTS, type RoomState, type Strategy } from './types'
  let { state, strategies }: { state: RoomState; strategies: Strategy[] } = $props()
  const o = $derived(state.options)
  const strategy = $derived(strategies.find((s) => s.id === o.strategy))
  const open = $derived(state.seats.filter((s) => !s.name).length)
  const local = ['localhost', '127.0.0.1'].includes(location.hostname)
  const settings = $derived([
    VARIANTS.find((v) => v[0] === o.variant)?.[1],
    o.memory_aids ? 'Memory aids on' : 'No memory aids',
    o.keep_score_on_strikeout ? 'Points kept after the third mistake' : 'Third mistake scores 0',
    ...(o.practice ? ['Practice mode'] : []),
    ...(o.strategy === 'hat' && o.calculator ? ['Calculator'] : []),
  ])
</script>

<h1>Room {state.code}</h1>
{#if open}
  <p>
    {#if local}Friends open this computer's network address and enter the code. The server must be started with <code>--lan</code>.
    {:else}Friends can open <b>{location.origin}/#/join/{state.code}</b>{/if}
  </p>
{/if}
<ol>
  {#each state.seats as s, i (i)}
    <li>
      {#if s.name}{s.name}{i === state.me ? ' (you)' : ''}{s.connected ? '' : ' (disconnected)'}{:else}<span class="soft">Open seat</span>{/if}
      {#if state.me === 0 && i > 0 && s.name && !s.bot}<button onclick={() => room.send({ type: 'remove', seat: i })}>Remove</button>{/if}
    </li>
  {/each}
</ol>
<ul>{#each settings as s (s)}<li>{s}</li>{/each}</ul>
<div class="row">
  {#if state.me === 0}<button class="main" disabled={open > 0} onclick={() => room.send({ type: 'start' })}>Start game</button>{:else}<span>Waiting for {state.seats[0].name} to start.</span>{/if}
  <button onclick={() => room.leave()}>Leave</button>
</div>
{#if room.error}<p class="error" role="alert">{room.error}</p>{/if}
<h1 class="agree">Agreed strategy: {strategy?.name}</h1>
<Rules {strategy} />

<style>
  li { margin-bottom: 0.3rem; }
  .agree { margin-top: 2rem; }
</style>
