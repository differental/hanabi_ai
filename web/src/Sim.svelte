<script lang="ts">
  import { onMount } from 'svelte'
  import { VARIANTS, api, post, type SimResult, type Strategy, type Variant } from './types'
  let { strategies }: { strategies: Strategy[] } = $props()
  type Status = { running: boolean; done: number; total: number; results: SimResult[] | null }

  let chosen = $state<string[]>(['conventions', 'value', 'hat'])
  let mix = $state('')
  let players = $state([2, 3, 4, 5])
  let variant = $state<Variant>('standard')
  let games = $state(500)
  let seed = $state(1)
  let status = $state.raw<Status | null>(null)
  let error = $state('')
  let timer = 0

  const refresh = async () => {
    try {
      status = await api<Status>('/api/sim')
      if (status.running) timer = window.setTimeout(refresh, 500)
    } catch (e) {
      error = (e as Error).message
    }
  }
  onMount(() => {
    refresh()
    return () => clearTimeout(timer)
  })
  const specs = $derived([...chosen, ...mix.split(',').map((x) => x.trim()).filter(Boolean)])
  const total = $derived(specs.length * players.length * games)
  const start = async () => {
    error = ''
    try {
      await api('/api/sim', post({ strategies: specs, players: [...players].sort(), variant, games, seed }))
    } catch (e) {
      error = (e as Error).message
    }
    clearTimeout(timer)
    refresh()
  }
  const label = (spec: string) => spec.split('+').map((id) => strategies.find((s) => s.id === id)?.name ?? id).join(' + ')
  const pct = (x: number) => `${(x * 100).toFixed(1)}%`
</script>

<h1>Simulations</h1>
<form onsubmit={(e) => { e.preventDefault(); start() }}>
  <fieldset><legend>Strategies</legend>
    {#each strategies as s (s.id)}<label class="check"><input type="checkbox" bind:group={chosen} value={s.id} />{s.name}</label>{/each}
  </fieldset>
  <fieldset><legend>Players</legend>
    {#each [2, 3, 4, 5] as n (n)}<label class="check"><input type="checkbox" bind:group={players} value={n} />{n}</label>{/each}
  </fieldset>
  <div class="fields">
    <label>Mixed tables (optional) <input bind:value={mix} placeholder="value+hat" /></label>
    <label>Cards <select bind:value={variant}>{#each VARIANTS as [v, text] (v)}<option value={v}>{text}</option>{/each}</select></label>
    <label>Games each <input type="number" min="1" max="100000" bind:value={games} required /></label>
    <label>First seed <input type="number" min="0" bind:value={seed} required /></label>
  </div>
  <div class="row">
    <button class="main" disabled={status?.running || !total}>Run {total.toLocaleString()} games</button>
    {#if status?.running}
      <progress max={status.total} value={status.done}></progress>
      <span>{status.done.toLocaleString()} of {status.total.toLocaleString()}</span>
      <button type="button" onclick={() => api('/api/sim', { method: 'DELETE' })}>Stop</button>
    {/if}
  </div>
  {#if error}<p class="error" role="alert">{error}</p>{/if}
</form>

{#if status?.results}
  {const r0 = $derived(status.results[0])}
  <h2>Results</h2>
  <p class="soft">{VARIANTS.find((v) => v[0] === r0.variant)?.[1]}, {r0.games.toLocaleString()} games per row. A third mistake scores 0.</p>
  <div class="scroll">
    <table>
      <thead><tr><th>Strategy</th><th>Players</th><th class="wide">Average score (of {r0.max_score})</th><th>Perfect</th><th>Three mistakes</th><th>Score distribution, 0 to {r0.max_score}</th><th>First game</th></tr></thead>
      <tbody>
        {#each status.results as r, i (i)}
          {const top = $derived(Math.max(...r.histogram))}
          <tr>
            <th scope="row">{label(r.strategy)}</th>
            <td>{r.players}</td>
            <td title="Standard error {r.stderr.toFixed(2)}. Cards played, ignoring the third-mistake rule: {r.mean_played.toFixed(2)}">
              <div class="bar"><span><i style:width="{(r.mean / r.max_score) * 100}%"></i></span>{r.mean.toFixed(1)}</div>
            </td>
            <td>{pct(r.perfect)}</td>
            <td>{pct(r.strikeout)}</td>
            <td>
              <div class="hist" role="img" aria-label="Most common score {r.histogram.indexOf(top)}">
                {#each r.histogram as n, x (x)}<span title="Score {x}: {n} games ({pct(n / r.games)})"><i style:height="{n ? Math.max(4, (n / top) * 100) : 0}%"></i></span>{/each}
              </div>
            </td>
            <td><a href="#/replay?strategy={encodeURIComponent(r.strategy)}&players={r.players}&variant={r.variant}&seed={r.seed}">Replay</a></td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
{/if}

<style>
  form { display: grid; gap: 0.9rem; margin-bottom: 2rem; }
  fieldset { border: 0; padding: 0; margin: 0; display: flex; flex-wrap: wrap; gap: 0.2rem 1.1rem; }
  legend { padding: 0; margin-bottom: 0.2rem; font-weight: 600; }
  .check { display: inline-flex; align-items: center; gap: 0.4rem; min-height: 1.9rem; }
  .fields { display: grid; grid-template-columns: repeat(auto-fit, minmax(11rem, 1fr)); gap: 1rem; max-width: 56rem; }
  .scroll { overflow-x: auto; }
  table { border-collapse: collapse; font-variant-numeric: tabular-nums; }
  th, td { text-align: left; padding: 0.35rem 1.25rem 0.35rem 0; white-space: nowrap; border-bottom: 1px solid var(--line); font-weight: normal; }
  thead th { font-weight: 600; }
  .wide { min-width: 15rem; }
  .bar { display: flex; align-items: center; gap: 0.6rem; }
  .bar span { flex: 1; background: var(--fill); }
  .bar i { display: block; height: 0.7rem; background: var(--blue); border-radius: 0 3px 3px 0; }
  .hist { display: flex; align-items: flex-end; height: 2rem; }
  .hist span { width: 7px; height: 100%; display: flex; align-items: flex-end; padding-right: 2px; }
  .hist i { width: 100%; background: var(--blue); }
</style>
