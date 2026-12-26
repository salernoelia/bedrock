<script lang="ts">
  // Adds a server account: Nextcloud signs in through the browser, OpenCloud and plain WebDAV take
  // an address, a user name and a password or app token. Used wherever a remote folder is chosen.
  import { commands, type Account_Serialize, type AccountKind } from "../lib/bindings";
  import { ACCOUNT_KINDS } from "../lib/accounts";
  import { attempt, keepAccount } from "../lib/app.svelte";

  interface Props {
    intro?: string;
    onadded: (account: Account_Serialize) => void;
    oncancel: () => void;
  }
  let { intro, onadded, oncancel }: Props = $props();

  let kind = $state<AccountKind>("nextcloud");
  let server = $state("https://");
  let user = $state("");
  let password = $state("");
  let busy = $state("");

  const browser = $derived(kind === "nextcloud");
  const ready = $derived(/^https?:\/\/.+/.test(server.trim()) && (browser || (user.trim() !== "" && password !== "")));
  const hint = $derived(
    kind === "nextcloud"
      ? "You confirm the sign-in in your browser."
      : kind === "opencloud"
        ? "Create one in OpenCloud under Account, App tokens. Your password is not accepted here."
        : "The address of the WebDAV folder, as your provider gives it.",
  );

  async function add() {
    if (!ready || busy) return;
    busy = browser ? "Finish signing in in the browser" : "Checking";
    const a = await attempt(
      kind === "nextcloud"
        ? commands.accountLogin(server.trim())
        : kind === "opencloud"
          ? commands.accountAddOpencloud(server.trim(), user.trim(), password)
          : commands.accountAddDav(server.trim(), user.trim(), password),
    );
    busy = "";
    if (a) onadded(keepAccount(a));
  }
</script>

<form
  class="form"
  onsubmit={(e) => {
    e.preventDefault();
    void add();
  }}
>
  {#if intro}<p class="muted">{intro}</p>{/if}
  <label class="form-row">
    <span>Server</span>
    <select class="input grow" bind:value={kind} disabled={!!busy}>
      {#each Object.entries(ACCOUNT_KINDS) as [k, label] (k)}
        <option value={k}>{label}</option>
      {/each}
    </select>
  </label>
  <label class="form-row">
    <span>Address</span>
    <input
      class="input grow"
      bind:value={server}
      placeholder={kind === "dav" ? "https://dav.example.com/files/me" : "https://cloud.example.com"}
      type="url"
      autocomplete="url"
      autocapitalize="off"
      spellcheck="false"
      disabled={!!busy}
    />
  </label>
  {#if !browser}
    <label class="form-row">
      <span>User name</span>
      <input
        class="input grow"
        bind:value={user}
        autocomplete="username"
        autocapitalize="off"
        spellcheck="false"
        disabled={!!busy}
      />
    </label>
    <label class="form-row">
      <span>{kind === "opencloud" ? "App token" : "Password"}</span>
      <input
        class="input grow"
        type="password"
        bind:value={password}
        autocomplete="current-password"
        disabled={!!busy}
      />
    </label>
  {/if}
  <p class="muted hint">{hint}</p>
  <button type="submit" hidden aria-hidden="true" tabindex="-1"></button>
</form>
<div class="form-actions">
  <span class="muted truncate">{busy}</span>
  <span>
    <button class="btn" onclick={oncancel}>Cancel</button>
    <button class="btn primary" onclick={add} disabled={!ready || !!busy}>
      {browser ? "Sign in" : "Add account"}
    </button>
  </span>
</div>

<style>
  p {
    margin: 0;
  }
  .hint {
    font-size: var(--size-small);
    padding-left: calc(var(--label-width) + var(--space-4));
  }
  :global(:root[data-phone]) .hint {
    padding-left: 0;
  }
</style>
