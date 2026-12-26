<script lang="ts">
  // Chooses a folder on a remote account: add one when there is none, pick the account, then walk
  // folders. Shared by the directory switcher and sync settings.
  import { commands, type Account_Serialize } from "../lib/bindings";
  import { ACCOUNT_KINDS, host } from "../lib/accounts";
  import { app, attempt } from "../lib/app.svelte";
  import { join, parent } from "../lib/paths";
  import Picker from "../lib/ui/Picker.svelte";
  import AccountForm from "./AccountForm.svelte";

  interface Props {
    action: string;
    onpick: (account: string, path: string) => void;
    oncancel: () => void;
  }
  let { action, onpick, oncancel }: Props = $props();

  const accounts = $derived(app.init?.config.accounts ?? []);
  let account = $state<string | null>(null);
  let adding = $state(false);
  let path = $state("");
  let folders = $state<string[]>([]);
  let query = $state("");
  let busy = $state("");

  const UP = "\u0000up";
  const items = $derived([
    ...(path ? [UP] : []),
    ...folders.filter((f) => f.toLowerCase().includes(query.toLowerCase())),
  ]);
  const current = $derived(accounts.find((a) => a.id === account));

  $effect(() => {
    if (account === null && !adding && accounts.length === 1) void browse(accounts[0]!.id, "");
  });

  async function browse(id: string, to: string) {
    busy = "Loading";
    const list = await attempt(commands.remoteFolders(id, to));
    busy = "";
    if (!list) return;
    account = id;
    path = to;
    folders = list;
    query = "";
  }

  async function added(a: Account_Serialize) {
    adding = false;
    await browse(a.id, "");
  }
</script>

{#if accounts.length === 0 || adding}
  <AccountForm
    intro={accounts.length === 0 ? "Connect a server to choose a folder." : undefined}
    onadded={added}
    oncancel={() => (accounts.length === 0 ? oncancel() : (adding = false))}
  />
{:else if account === null}
  <Picker items={accounts} bind:query placeholder="Choose an account" onselect={(a) => browse(a.id, "")}>
    {#snippet row(a)}
      <span class="truncate name">{a.user}</span><span class="meta truncate">{ACCOUNT_KINDS[a.kind]}, {host(a)}</span>
    {/snippet}
    {#snippet footer()}
      <button class="btn" onclick={() => (adding = true)}>Add account</button>
      <button class="btn" onclick={oncancel}>Cancel</button>
    {/snippet}
  </Picker>
{:else}
  <Picker
    {items}
    bind:query
    placeholder={`/${path}`}
    empty={busy || "No folders here"}
    onselect={(f) => browse(account!, f === UP ? parent(path) : join(path, f))}
  >
    {#snippet row(f)}
      {#if f === UP}
        <span class="muted">..</span>
      {:else}
        <span class="truncate">{f}</span>
      {/if}
    {/snippet}
    {#snippet footer()}
      <span class="muted truncate where">{current?.user} · /{path}</span>
      {#if accounts.length > 1}
        <button class="btn" onclick={() => (account = null)}>Accounts</button>
      {:else}
        <button class="btn" onclick={() => (adding = true)}>Add account</button>
      {/if}
      <button class="btn" onclick={oncancel}>Cancel</button>
      <button class="btn primary" onclick={() => onpick(account!, path)}>{action}</button>
    {/snippet}
  </Picker>
{/if}

<style>
  .name {
    flex: 0 1 auto;
    font-weight: var(--weight-strong);
  }
  .where {
    flex: 1;
    min-width: 0;
  }
</style>
