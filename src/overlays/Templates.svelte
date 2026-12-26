<script lang="ts">
  import { commands } from "../lib/bindings";
  import { app, attempt, newNoteFromTemplate } from "../lib/app.svelte";
  import { stem } from "../lib/paths";
  import { focusedEditor } from "../editor/actions";
  import Modal from "../lib/ui/Modal.svelte";
  import Picker from "../lib/ui/Picker.svelte";

  let { mode }: { mode: "insert" | "new" } = $props();
  let query = $state("");
  let all = $state<string[]>([]);
  void commands
    .templates()
    .then((t) => (all = t))
    .catch(() => undefined);
  const items = $derived(all.filter((t) => t.toLowerCase().includes(query.toLowerCase())));

  async function select(path: string) {
    app.overlay = null;
    if (mode === "new") return newNoteFromTemplate(path);
    const h = focusedEditor();
    if (!h) return;
    const text = await attempt(commands.templateRender(path, stem(h.path)));
    if (text !== undefined) {
      h.view.dispatch(h.view.state.replaceSelection(text));
      h.view.focus();
    }
  }
</script>

<Modal onclose={() => (app.overlay = null)}>
  <Picker
    {items}
    bind:query
    placeholder={mode === "new" ? "New note from template" : "Insert template"}
    onselect={select}
    empty="No templates in the templates folder"
  >
    {#snippet row(t: string)}<span class="truncate">{stem(t)}</span>{/snippet}
  </Picker>
</Modal>
