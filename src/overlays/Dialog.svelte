<script lang="ts">
  import { untrack } from "svelte";
  import { app } from "../lib/app.svelte";
  import Modal from "../lib/ui/Modal.svelte";

  const o = $derived(app.dialog);
  let value = $state(untrack(() => (o?.kind === "prompt" ? o.value : "")));

  function finish(ok: boolean) {
    const cur = app.dialog;
    app.dialog = null;
    if (cur?.kind === "prompt") cur.resolve(ok ? value.trim() : null);
    else if (cur?.kind === "confirm") cur.resolve(ok);
  }
</script>

<Modal onclose={() => finish(false)} compact>
  <div class="form">
    <div class="form-title">{o?.title ?? ""}</div>
    {#if o?.kind === "prompt"}
      <input
        class="input large"
        bind:value
        aria-label={o.title}
        list={o.suggestions.length ? "suggestions" : undefined}
        autocomplete="off"
        enterkeyhint="done"
      />
      <datalist id="suggestions">
        {#each o.suggestions as x (x)}<option value={x}></option>{/each}
      </datalist>
    {/if}
  </div>
  <div class="form-actions">
    <button class="btn" onclick={() => finish(false)}>Cancel</button>
    <button class="btn primary" onclick={() => finish(true)}>{o?.kind === "confirm" ? o.action : "Done"}</button>
  </div>
</Modal>
