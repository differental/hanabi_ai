<script lang="ts">
  import { marked } from 'marked'
  import type { Strategy } from './types'
  let { strategy }: { strategy: Strategy | undefined } = $props()
  // The text ships with the server, so it is safe to insert as HTML.
  const html = $derived(marked.parse((strategy?.rules ?? '').replace(/^# .*\n/, ''), { async: false }))
</script>

<article>{@html html}</article>

<style>
  article { max-width: 70ch; }
  article :global(h2) { margin-top: 1.25rem; }
  article :global(ul), article :global(ol) { padding-left: 1.4rem; }
  article :global(table) { border-collapse: collapse; display: block; overflow-x: auto; margin-bottom: 1rem; }
  article :global(td), article :global(th) { border: 1px solid var(--line); padding: 0.3rem 0.6rem; text-align: left; }
</style>
