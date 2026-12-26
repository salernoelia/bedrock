<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import { commands } from "../../lib/bindings";
  import { separator, showMenu } from "../../lib/menu.svelte";
  import { asList, display, isPeople, targetOf, withItem, type Target, type Value } from "./values";

  // A list property: its values as pills, and a field that adds one. Tags and people are suggested.
  interface Props {
    key: string;
    value: Value;
    readonly: boolean;
    onset: (value: string[]) => void;
    onopen: (target: Target) => void;
  }
  let { key, value, readonly, onset, onopen }: Props = $props();

  interface Suggestion {
    label: string;
    detail?: string;
  }
  const items = $derived(asList(value));
  let editing = $state<number | null>(null);
  let draft = $state("");
  let suggestions = $state<Suggestion[]>([]);
  let picked = $state(0);
  let asked = 0;

  async function lookup(query: string): Promise<Suggestion[]> {
    if (key === "tags") {
      const tags = await commands.switcherTags(query.replace(/^#+/, "")).catch(() => []);
      return tags.map((t) => ({ label: t.name, detail: String(t.count) }));
    }
    if (!isPeople(key) || !query) return [];
    const people = await commands.contacts(query, null).catch(() => []);
    return people.map((c) => ({ label: c.full_name, detail: c.org ?? c.emails[0] }));
  }

  async function suggest() {
    const mine = ++asked;
    const found = await lookup(draft.trim());
    if (mine !== asked) return;
    suggestions = found.filter((s) => !items.includes(s.label)).slice(0, 8);
    picked = 0;
  }

  function dismiss() {
    asked++;
    suggestions = [];
  }

  function add(text = draft) {
    const next = withItem(key, items, text);
    draft = "";
    dismiss();
    if (next) onset(next);
  }

  function keydown(e: KeyboardEvent) {
    if (e.isComposing) return;
    const n = suggestions.length;
    if (n && (e.key === "ArrowDown" || e.key === "ArrowUp"))
      picked = (picked + (e.key === "ArrowDown" ? 1 : n - 1)) % n;
    else if (e.key === "Enter") {
      // With nothing typed Enter keeps to itself: the list then only shows what there is.
      if (draft.trim()) add(suggestions[picked]?.label);
    } else if (e.key === "Escape") {
      // Abandons what was typed; clearing first keeps the blur from committing it.
      draft = "";
      (e.currentTarget as HTMLInputElement).blur();
    } else if (e.key === "Backspace" && !draft && items.length) onset(items.slice(0, -1));
    else return;
    e.preventDefault();
  }

  function commitEdit(i: number, text: string) {
    if (editing !== i) return;
    editing = null;
    const next = text.trim();
    if (next !== items[i]) onset(next ? items.map((x, j) => (j === i ? next : x)) : items.filter((_, j) => j !== i));
  }

  const remove = (i: number) => onset(items.filter((_, j) => j !== i));

  function click(i: number, target: Target | null) {
    if (target) onopen(target);
    else if (!readonly) editing = i;
  }

  function menuFor(e: MouseEvent, i: number, item: string, target: Target | null) {
    showMenu(e, [
      ...(target ? [{ label: target.kind === "tag" ? "Show notes with tag" : "Open", run: () => onopen(target) }] : []),
      ...(readonly ? [] : [{ label: "Edit", run: () => (editing = i) }]),
      { label: "Copy", run: () => navigator.clipboard.writeText(item) },
      ...(readonly ? [] : [separator, { label: "Remove", danger: true, run: () => remove(i) }]),
    ]);
  }

  function selectAll(el: HTMLInputElement) {
    el.focus();
    el.select();
  }
</script>

{#each items as item, i (i)}
  {#if editing === i}
    <input
      class="input compact edit"
      value={item}
      use:selectAll
      aria-label="Edit {item}"
      autocapitalize="off"
      onkeydown={(e) => {
        if (e.key === "Enter") commitEdit(i, e.currentTarget.value);
        if (e.key === "Escape") {
          e.preventDefault();
          editing = null;
        }
      }}
      onblur={(e) => commitEdit(i, e.currentTarget.value)}
    />
  {:else}
    {@const target = targetOf(key, item)}
    <span class="chip" class:tag={target?.kind === "tag"} class:link={target && target.kind !== "tag"}>
      <button
        class="chip-label"
        title={item}
        onclick={() => click(i, target)}
        oncontextmenu={(e) => menuFor(e, i, item, target)}
      >
        {display(item)}
      </button>
      {#if !readonly}
        <button class="chip-remove" aria-label="Remove {item}" onclick={() => remove(i)}><X size={12} /></button>
      {/if}
    </span>
  {/if}
{/each}
{#if !readonly}
  <span class="add">
    <input
      class="value-field"
      bind:value={draft}
      placeholder={items.length ? "" : "Empty"}
      aria-label="Add to {key}"
      autocomplete="off"
      autocapitalize={isPeople(key) ? "words" : "off"}
      autocorrect="off"
      spellcheck="false"
      enterkeyhint="done"
      onfocus={suggest}
      oninput={suggest}
      onkeydown={keydown}
      onblur={() => add()}
    />
    {#if suggestions.length}
      <div class="suggest" role="listbox" aria-label="Suggestions">
        {#each suggestions as s, j (s.label)}
          <!-- On mousedown, whose default would move the focus and commit what was typed so far. -->
          <button
            class="suggestion"
            class:active={j === picked}
            role="option"
            aria-selected={j === picked}
            tabindex="-1"
            onmousedown={(e) => {
              e.preventDefault();
              add(s.label);
            }}
          >
            <span class="truncate">{s.label}</span>
            {#if s.detail}<span class="meta">{s.detail}</span>{/if}
          </button>
        {/each}
      </div>
    {/if}
  </span>
{/if}

<style>
  .edit {
    width: 200px;
    max-width: 100%;
  }
  .add {
    position: relative;
    flex: 1 1 48px;
    min-width: 48px;
    display: flex;
  }
  .suggest {
    position: absolute;
    top: calc(100% + var(--space-1));
    left: 0;
    z-index: 10;
    width: max-content;
    min-width: min(240px, 60vw);
    max-width: min(360px, 60vw);
    max-height: 40vh;
    overflow-y: auto;
    padding: var(--space-1);
    background: var(--bg-raised);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-surface);
    box-shadow: var(--shadow);
    display: flex;
    flex-direction: column;
  }
  .suggestion {
    flex: none;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--space-3);
    height: var(--control);
    padding: 0 var(--space-3);
    border: none;
    border-radius: var(--radius-control);
    background: none;
    text-align: left;
    cursor: pointer;
  }
  .suggestion.active {
    background: var(--bg-active);
  }
</style>
