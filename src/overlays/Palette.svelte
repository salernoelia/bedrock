<script lang="ts">
  import { app } from "../lib/app.svelte";
  import { available, commandList, hotkeys, type Command } from "../commands";
  import { raiseKeyboard } from "../lib/keyboard.svelte";
  import { label } from "../lib/keys";
  import Modal from "../lib/ui/Modal.svelte";
  import Picker from "../lib/ui/Picker.svelte";

  let query = $state("");
  // Commands available when the palette opened; `when` reads the focused tab, which the palette does not change.
  const pool = commandList.filter((c) => c.id !== "palette" && available(c));

  // Recently run commands come first, most recent on top. A per-device convenience, so local storage.
  const KEY = "bedrock.recentCommands";
  const recent: string[] = (() => {
    try {
      return JSON.parse(localStorage.getItem(KEY) ?? "[]") as string[];
    } catch {
      return [];
    }
  })();
  const rank = (c: Command) => {
    const i = recent.indexOf(c.id);
    return i < 0 ? recent.length : i;
  };

  const items = $derived.by(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean);
    return pool
      .filter((c) => {
        const text = `${c.title} ${c.keywords ?? ""}`.toLowerCase();
        return words.every((w) => text.includes(w));
      })
      .sort((a, b) => rank(a) - rank(b));
  });

  function select(c: Command) {
    try {
      localStorage.setItem(KEY, JSON.stringify([c.id, ...recent.filter((id) => id !== c.id)].slice(0, 20)));
    } catch {
      // Without storage the order simply stays the default.
    }
    // Editing commands take the focus next; until then the keyboard stays up instead of bouncing.
    raiseKeyboard(300);
    app.overlay = null;
    setTimeout(() => void c.run(), 0);
  }
</script>

<Modal onclose={() => (app.overlay = null)}>
  <Picker {items} bind:query placeholder="Type a command" onselect={select}>
    {#snippet row(c: Command)}
      <span class="truncate grow">{c.title}</span>
      {#if hotkeys(c.id)[0]}<kbd>{label(hotkeys(c.id)[0] ?? "")}</kbd>{/if}
    {/snippet}
  </Picker>
</Modal>
