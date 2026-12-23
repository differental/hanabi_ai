<script lang="ts">
  import { COLORS, LETTERS, score, suits, type Table } from './types'
  let { table }: { table: Table } = $props()
  const n = $derived(suits(table.config.variant))
  const gone = $derived(
    COLORS.slice(0, n)
      .map((name, c) => ({ name, ranks: [1, 2, 3, 4, 5].flatMap((r) => Array(table.discards[c * 5 + r - 1]).fill(r)) }))
      .filter((x) => x.ranks.length),
  )
</script>

<div class="stacks">
  {#each { length: n } as _, c (c)}
    <span class={['stack', `c${c}`, { empty: !table.stacks[c] }]} role="img" aria-label="{COLORS[c]}: {table.stacks[c]} of 5 played">{LETTERS[c]}{table.stacks[c]}</span>
  {/each}
</div>
<p class="facts">
  <span>Score <b>{score(table)}</b> of {n * 5}</span>
  <span>Clue tokens <b>{table.clues}</b> of 8</span>
  <span class={{ error: table.strikes > 0 }}>Mistakes <b>{table.strikes}</b> of 3</span>
  <span>Deck <b>{table.deck}</b></span>
  {#if table.final_turns !== null && !table.over}<span class="error">Turns left <b>{table.final_turns}</b></span>{/if}
</p>
<p class="facts small">
  <span>Discards:</span>
  {#each gone as g (g.name)}<span>{g.name} {g.ranks.join(', ')}</span>{:else}<span>none</span>{/each}
</p>

<style>
  .stacks { display: flex; gap: 0.5rem; margin-bottom: 0.6rem; }
  .stack { width: 3.2rem; height: 4.2rem; border-radius: 4px; display: grid; place-items: center; font-size: 1.25rem; font-weight: 600; }
  .empty { background: #fff; color: var(--soft); box-shadow: none; border: 1px dashed #999; }
  .facts { display: flex; flex-wrap: wrap; gap: 0.1rem 1.25rem; margin-bottom: 0.4rem; max-width: none; }
</style>
