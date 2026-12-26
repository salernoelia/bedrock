<script lang="ts">
  import ChevronRight from "@lucide/svelte/icons/chevron-right";
  import { commands, type Prop } from "../../lib/bindings";
  import { app, attempt, openLink, openSwitcherForTag, prompt } from "../../lib/app.svelte";
  import { showMenu } from "../../lib/menu.svelte";
  import { openPerson } from "../contacts/open.svelte";
  import ListValue from "./ListValue.svelte";
  import { display, isEmpty, kindOfValue, targetOf, type Target, type Value } from "./values";

  interface Props {
    props: Prop[];
    path: string;
    onset: (key: string, value: Value) => void;
    /** Viewing a note: values can be followed but not changed. */
    readonly?: boolean;
  }
  let { props, path, onset, readonly = false }: Props = $props();

  // Folded on phones until opened there, so a note starts with its text. Remembered per device.
  const FOLD = "bedrock.propertiesFolded";
  let folded = $state(app.phone && localStorage.getItem(FOLD) !== "no");
  function toggleFold() {
    folded = !folded;
    localStorage.setItem(FOLD, folded ? "yes" : "no");
  }

  /** The link-valued text property being edited as text. */
  let editing = $state<string | null>(null);
  let added = $state<string[]>([]);
  let root: HTMLDivElement | undefined = $state();

  const rows = $derived.by(() => {
    const permanent = app.settings?.permanentProps ?? [];
    const found = new Map(props.map((p) => [p.key, p.value]));
    return [...new Set([...permanent, ...found.keys(), ...added])]
      .map((key) => {
        const value = found.get(key) ?? null;
        return { key, value, kind: kindOfValue(key, value, permanent) };
      })
      .filter((r) => !readonly || !isEmpty(r.value));
  });
  const filled = $derived(props.filter((p) => !isEmpty(p.value)).length);

  const INPUT = { number: "number", date: "date", datetime: "datetime-local", text: "text" } as const;

  function open(target: Target) {
    if (target.kind === "tag") openSwitcherForTag(target.to);
    else if (target.kind === "person") void openPerson(target.to);
    else if (target.kind === "note") void openLink(target.to, path);
    else void attempt(commands.openUrl(target.to));
  }

  function linkMenu(e: MouseEvent, key: string, value: string, target: Target) {
    showMenu(e, [
      { label: "Open", run: () => open(target) },
      ...(readonly ? [] : [{ label: "Edit", run: () => (editing = key) }]),
      { label: "Copy", run: () => navigator.clipboard.writeText(value) },
    ]);
  }

  function focusWhen(el: HTMLInputElement, on: boolean) {
    if (!on) return;
    el.focus();
    el.select();
  }

  /** Focuses the first property field, as Tab from the title does. */
  export function focusFirst(): boolean {
    const first = root?.querySelector<HTMLElement>(".value :is(input, textarea, button)");
    first?.focus();
    return !!first;
  }

  export async function addProperty() {
    const known = await commands.propKeys().catch(() => []);
    const key = (
      await prompt(
        "Property name",
        "",
        known.filter((k) => !rows.some((r) => r.key === k)),
      )
    )?.trim();
    if (!key) return;
    folded = false;
    if (!rows.some((r) => r.key === key)) added.push(key);
  }
</script>

<div class="props note-panel" bind:this={root}>
  {#if app.phone && (!readonly || filled)}
    <button class="fold" aria-expanded={!folded} onclick={toggleFold}>
      <span class="caret" class:open={!folded}><ChevronRight size={16} /></span>
      Properties
      {#if folded && filled}<span class="meta">{filled}</span>{/if}
    </button>
  {/if}
  {#if !folded}
    {#each rows as row (row.key)}
      {@const target = typeof row.value === "string" ? targetOf(row.key, row.value) : null}
      <div class="prop">
        <span class="key truncate" title={row.key}>{row.key}</span>
        <div class="value">
          {#if row.kind === "list"}
            <ListValue key={row.key} value={row.value} {readonly} onset={(v) => onset(row.key, v)} onopen={open} />
          {:else if row.kind === "checkbox"}
            <input
              type="checkbox"
              checked={row.value === true}
              disabled={readonly}
              onchange={(e) => onset(row.key, e.currentTarget.checked)}
              aria-label={row.key}
            />
          {:else if target && editing !== row.key}
            <button
              class="value-field link truncate"
              title={String(row.value)}
              onclick={() => open(target)}
              oncontextmenu={(e) => linkMenu(e, row.key, String(row.value), target)}
            >
              {display(String(row.value))}
            </button>
          {:else}
            <input
              class="value-field"
              {readonly}
              aria-label={row.key}
              title={row.value === null ? undefined : String(row.value)}
              use:focusWhen={editing === row.key}
              type={INPUT[row.kind]}
              value={row.value === null ? "" : String(row.value)}
              placeholder="Empty"
              enterkeyhint="done"
              onblur={() => (editing = null)}
              onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
              onchange={(e) => {
                const raw = e.currentTarget.value;
                onset(row.key, row.kind === "number" && raw !== "" ? Number(raw) : raw);
              }}
            />
          {/if}
        </div>
      </div>
    {/each}
    {#if !readonly}
      <button class="btn ghost compact add-prop" onclick={addProperty}>Add property</button>
    {/if}
  {/if}
</div>

<style>
  /* Obsidian's properties: a key column, values as pills, one comfortable row height. */
  .props {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: var(--space-2) 0 var(--space-3);
    border-bottom: var(--border) solid var(--border-color);
    font-size: var(--size-ui);
  }
  :global([data-phone]) .props {
    padding: 0;
  }
  .fold {
    display: flex;
    align-items: center;
    gap: var(--space-1);
    height: var(--control);
    padding: 0;
    border: none;
    background: none;
    color: var(--text-muted);
    text-align: left;
  }
  .caret {
    display: inline-flex;
    transition: transform var(--motion-sheet);
  }
  .caret.open {
    transform: rotate(90deg);
  }
  .prop {
    display: grid;
    grid-template-columns: min(var(--key-width), 30%) minmax(0, 1fr);
    column-gap: var(--space-1);
    min-height: var(--control);
    border-radius: var(--radius-control);
  }
  .prop:hover,
  .prop:focus-within {
    background: var(--bg-hover);
  }
  .key {
    padding: 0 var(--space-2);
    line-height: var(--control);
    color: var(--text-muted);
  }
  .value {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--space-1);
    min-width: 0;
    padding: calc((var(--control) - var(--chip)) / 2) var(--space-1);
  }
  .link {
    flex: 0 1 auto;
    min-width: 0;
    color: var(--accent-text);
    cursor: pointer;
  }
  .link:hover {
    text-decoration: underline;
    text-underline-offset: 2px;
  }
  .add-prop {
    align-self: flex-start;
    color: var(--text-faint);
  }
</style>
