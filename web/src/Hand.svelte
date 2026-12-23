<script lang="ts">
  import { COLORS, LETTERS, clueName, suits, type Clue, type Held, type Variant } from './types'
  type Props = {
    hand: Held[]
    variant: Variant
    aids: boolean
    touched?: number[]
    selected?: number | null
    onpick?: (slot: number) => void
  }
  let { hand, variant, aids, touched = [], selected = null, onpick }: Props = $props()
  // Newest card first, as position 1.
  const slots = $derived(hand.map((_, i) => hand.length - 1 - i))
  const marks = (h: Held): Clue[] => [...new Set(h.marks.map((m) => JSON.stringify(m)))].map((m) => JSON.parse(m))
  const can = (mask: number, c: number, r: number) => (mask >> (c * 5 + r)) & 1
  const label = (h: Held, pos: number) =>
    `Position ${pos}: ${h.card ? `${COLORS[h.card.color]} ${h.card.rank}` : 'hidden card'}` +
    (h.marks.length ? `, clued ${marks(h).map(clueName).join(' and ')}` : '')
</script>

<ol>
  {#each slots as slot, i (hand[slot].id)}
    {const h = $derived(hand[slot])}
    <li>
      <button
        class={['card', h.card ? `c${h.card.color}` : 'hidden', { touched: touched.includes(slot), selected: selected === slot }]}
        aria-label={label(h, i + 1)}
        aria-pressed={onpick ? selected === slot : undefined}
        disabled={!onpick}
        onclick={() => onpick?.(slot)}
      >{h.card ? `${LETTERS[h.card.color]}${h.card.rank}` : '?'}</button>
      {#if aids}
        <span class="marks">
          {#each marks(h) as m (clueName(m))}
            <i class={'color' in m ? `c${m.color}` : 'num'} title="Clued {clueName(m)}">{'color' in m ? LETTERS[m.color] : m.rank}</i>
          {/each}
        </span>
        <!-- Nothing is known yet while every identity is possible. -->
        <span class={['grid', { unknown: h.mask === 2 ** (suits(variant) * 5) - 1 }]} title="What this card can still be: one row per colour, numbers 1 to 5">
          {#each { length: suits(variant) } as _, c (c)}
            {#each { length: 5 } as _, r (r)}<i class={can(h.mask, c, r) ? `c${c}` : ''}></i>{/each}
          {/each}
        </span>
      {/if}
    </li>
  {/each}
</ol>

<style>
  ol { list-style: none; margin: 0; padding: 0; display: flex; gap: 0.5rem; }
  li { display: flex; flex-direction: column; align-items: center; gap: 0.25rem; }
  .card { width: 3.2rem; height: 4.2rem; padding: 0; border: 0; border-radius: 4px; font-size: 1.25rem; font-weight: 600; }
  .card:disabled { opacity: 1; }
  .card:hover:not(:disabled) { outline: 2px solid var(--soft); }
  .hidden, .hidden:hover:not(:disabled) { background: #dcdcdc; }
  .touched { outline: 3px solid var(--mark); outline-offset: 1px; }
  .selected, .selected:hover:not(:disabled) { outline: 3px solid var(--blue); outline-offset: 1px; }
  .marks { display: flex; gap: 2px; min-height: 1.1rem; }
  .marks i { width: 1.1rem; height: 1.1rem; border-radius: 2px; font-weight: 600; font-size: 0.75rem; font-style: normal; line-height: 1.1rem; text-align: center; }
  .num { background: #444; color: #fff; }
  .grid { display: grid; grid-template-columns: repeat(5, 7px); gap: 1px; }
  .unknown { visibility: hidden; }
  .grid i { width: 7px; height: 7px; }
</style>
