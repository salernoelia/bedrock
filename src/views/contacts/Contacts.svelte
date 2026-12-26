<script lang="ts">
  import { commands, type ContactSummary_Serialize } from "../../lib/bindings";
  import { raiseKeyboard } from "../../lib/keyboard.svelte";
  import { showMenu } from "../../lib/menu.svelte";
  import { hasCalendars, watchCalendars } from "../tasks/cal";
  import ContactEditor from "./ContactEditor.svelte";
  import { contactRequest, deleteContact } from "./open.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  let query = $state("");
  let group = $state<string | null>(null);
  let groups = $state<string[]>([]);
  let list = $state<ContactSummary_Serialize[]>([]);
  let editing = $state<{ href: string | null } | null>(null);

  let asked = 0;
  async function reload() {
    const mine = ++asked;
    const [names, found] = await Promise.all([
      commands.contactGroups().catch(() => []),
      commands.contacts(query, group).catch(() => []),
    ]);
    if (mine !== asked) return;
    groups = names;
    list = found;
  }

  function create() {
    raiseKeyboard();
    editing = { href: null };
  }

  $effect(() => watchCalendars(() => void reload()));
  $effect(() => {
    void query;
    void group;
    void reload();
  });
  // Opening a contact from elsewhere (the responsible property) lands here.
  $effect(() => {
    if (contactRequest.href) {
      editing = { href: contactRequest.href };
      contactRequest.href = null;
    }
  });
</script>

<ToolView>
  {#snippet bar()}
    <input class="input grow" bind:value={query} placeholder="Search contacts" aria-label="Search contacts" />
    <button class="btn" onclick={create}>New</button>
    {#if groups.length}
      <select class="input full" bind:value={group} aria-label="Group">
        <option value={null}>All contacts</option>
        {#each groups as g (g)}<option value={g}>{g}</option>{/each}
      </select>
    {/if}
  {/snippet}
  {#if !hasCalendars()}
    <EmptyState message="Connect an account with calendars and contacts in settings" />
  {:else if list.length === 0}
    <EmptyState message={query ? "No matches" : "No contacts"} />
  {/if}
  {#each list as c (c.href)}
    <Row
      label={c.full_name || c.emails[0] || "Unnamed"}
      meta={c.org ?? undefined}
      title={c.org ? `${c.full_name}, ${c.org}` : c.full_name}
      onclick={() => (editing = { href: c.href })}
      oncontextmenu={(e) =>
        showMenu(e, [
          { label: "Edit", run: () => (editing = { href: c.href }) },
          ...(c.emails[0]
            ? [{ label: "Copy email", run: () => navigator.clipboard.writeText(c.emails[0] ?? "") }]
            : []),
          ...(c.phones[0]
            ? [{ label: "Copy phone", run: () => navigator.clipboard.writeText(c.phones[0] ?? "") }]
            : []),
          { label: "Delete", danger: true, run: () => deleteContact(c.href, c.full_name) },
        ])}
    />
  {/each}
</ToolView>

{#if editing}
  <ContactEditor href={editing.href} onclose={() => (editing = null)} />
{/if}
