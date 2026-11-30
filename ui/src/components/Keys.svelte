<script lang="ts">
  import { keyName, sortCombo } from "../lib/keys";
  let { combo }: { combo: string[] | undefined } = $props();
</script>

{#if combo && combo.length}
  <span class="keys">
    {#each sortCombo(combo) as k, i}
      {#if i > 0}<span class="plus">+</span>{/if}<kbd>{keyName(k)}</kbd>
    {/each}
  </span>
{:else}
  <span class="unset">nessuna</span>
{/if}

<style>
  .keys { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 2px; }
  .plus { color: var(--dim); font-size: 11px; margin: 0 2px; }
  .unset { color: var(--dim); font-family: var(--f-mono); font-size: 11px; }
</style>
