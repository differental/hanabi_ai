<script lang="ts">
  import Game from './Game.svelte'
  import Home from './Home.svelte'
  import Lobby from './Lobby.svelte'
  import Replay from './Replay.svelte'
  import Rules from './Rules.svelte'
  import Sim from './Sim.svelte'
  import { room } from './room.svelte'
  import { api, type Strategy } from './types'

  let hash = $state(location.hash)
  let strategies = $state<Strategy[]>([])
  let failed = $state('')
  api<Strategy[]>('/api/strategies').then((s) => (strategies = s), (e) => (failed = e.message))
  const page = $derived(hash.split('/')[1]?.split('?')[0] ?? '')
  const pages = [['strategies', 'Strategies'], ['sim', 'Simulations'], ['replay', 'Replay']]
</script>

<svelte:window onhashchange={() => (hash = location.hash)} />

<nav>
  <b>Hanabi</b>
  <a href="#/" aria-current={!pages.some((p) => p[0] === page) ? 'page' : undefined}>Play</a>
  {#each pages as [id, name] (id)}<a href="#/{id}" aria-current={page === id ? 'page' : undefined}>{name}</a>{/each}
</nav>
<main>
  {#if failed}<p class="error">Can't load from the server: {failed}</p>{/if}
  {#if page === 'sim'}
    <Sim {strategies} />
  {:else if page === 'replay'}
    {#key hash}<Replay {hash} />{/key}
  {:else if page === 'strategies'}
    <h1>Strategies</h1>
    <p>Everyone at a table agrees on one of these before the game. During the game, clues are the only communication.</p>
    {#each strategies as s (s.id)}
      <details><summary><b>{s.name}.</b> {s.summary}</summary><Rules strategy={s} /></details>
    {/each}
  {:else if room.state?.phase === 'lobby'}
    <Lobby state={room.state} {strategies} />
  {:else if room.state}
    <Game state={room.state} {strategies} />
  {:else}
    <Home {strategies} invite={page === 'join' ? (hash.split('/')[2] ?? '') : ''} />
  {/if}
</main>

<style>
  nav { display: flex; flex-wrap: wrap; gap: 0.25rem 1.25rem; padding: 0.7rem 1.25rem; border-bottom: 1px solid var(--line); }
  a { color: var(--text); text-decoration: none; }
  a:hover, a[aria-current] { text-decoration: underline; text-underline-offset: 0.3em; }
  main { padding: 1.25rem; max-width: 80rem; }
</style>
