<script lang="ts">
  import {
    commands,
    events,
    type Account_Serialize,
    type AddressBook,
    type Calendar_Serialize,
  } from "../../lib/bindings";
  import { ACCOUNT_KINDS, host } from "../../lib/accounts";
  import { app, attempt, confirm, saveSettings } from "../../lib/app.svelte";
  import { listen } from "../../lib/listen";
  import Modal from "../../lib/ui/Modal.svelte";
  import SettingsGroup from "../../lib/ui/SettingsGroup.svelte";
  import SettingRow from "../../lib/ui/SettingRow.svelte";
  import AccountForm from "../AccountForm.svelte";

  const s = $derived(app.settings);
  const accounts = $derived(app.init?.config.accounts ?? []);
  let adding = $state(false);
  let calendars = $state<Calendar_Serialize[]>([]);
  let books = $state<AddressBook[]>([]);

  const DUE_DAYS = [
    ["none", "No date"],
    ["0", "Today"],
    ["1", "Tomorrow"],
    ["7", "In a week"],
  ] as const;

  $effect(() => {
    void loadCollections();
    // Sync after a login or account change lands later; show its calendars as soon as it does.
    return listen(events.calChanged, () => void loadCollections());
  });

  async function loadCollections() {
    calendars = await commands.calCalendars().catch(() => []);
    books = await commands.contactBooks().catch(() => []);
  }

  const save = () => void saveSettings();

  async function updateAccount(a: Account_Serialize) {
    // One calendar account at a time, as the core enforces.
    if (a.calendars) for (const x of accounts) if (x.id !== a.id) x.calendars = false;
    await attempt(commands.accountUpdate($state.snapshot(a)));
    await loadCollections();
    if (a.calendars) void commands.calSync().catch(() => undefined);
  }

  async function removeAccount(a: Account_Serialize) {
    if (!(await confirm(`Remove ${a.user} on ${host(a)}?`, "Remove"))) return;
    if ((await attempt(commands.accountRemove(a.id))) === undefined) return;
    if (app.init) app.init.config.accounts = app.init.config.accounts.filter((x) => x.id !== a.id);
    await loadCollections();
  }
</script>

<SettingsGroup note={accounts.length ? "" : "No accounts yet. Add one to sync files, calendars and contacts."}>
  {#each accounts as a (a.id)}
    <SettingRow label={a.user} description={`${ACCOUNT_KINDS[a.kind]}, ${host(a)}`}>
      <button class="btn ghost compact danger" onclick={() => removeAccount(a)}>Remove</button>
    </SettingRow>
    <SettingRow label="Calendars and contacts" description={`Sync them from ${host(a)}.`} toggle>
      <input type="checkbox" bind:checked={a.calendars} onchange={() => updateAccount(a)} />
    </SettingRow>
  {/each}
  {#snippet after()}
    <button class="btn" onclick={() => (adding = true)}>Add account</button>
  {/snippet}
</SettingsGroup>
{#if calendars.length}
  <SettingsGroup title="Calendars" note="Hidden calendars still sync but stay out of tasks and agenda.">
    {#each calendars as c (c.href)}
      <SettingRow label={c.name} toggle>
        {#snippet lead()}
          <span class="swatch" style:background={c.color ?? "var(--accent)"}></span>
        {/snippet}
        <input
          type="checkbox"
          checked={c.visible}
          aria-label="Show {c.name}"
          onchange={(e) => attempt(commands.calSetVisible(c.href, e.currentTarget.checked))}
        />
      </SettingRow>
    {/each}
  </SettingsGroup>
{/if}
{#if calendars.length && s}
  <SettingsGroup title="New tasks" note="Applies when a task is added without a due date.">
    <SettingRow label="Due">
      <select
        class="input"
        value={s.taskDueDays === null ? "none" : String(s.taskDueDays)}
        onchange={(e) => {
          const v = e.currentTarget.value;
          s.taskDueDays = v === "none" ? null : Number(v);
          save();
        }}
        aria-label="New tasks are due"
      >
        {#each DUE_DAYS as [value, name] (value)}
          <option {value}>{name}</option>
        {/each}
      </select>
    </SettingRow>
    {#if s.taskDueDays !== null}
      <SettingRow label="At" description="Empty makes it an all-day date.">
        <input
          class="input"
          type="time"
          value={s.taskDueTime}
          onchange={(e) => {
            s.taskDueTime = e.currentTarget.value;
            save();
          }}
          aria-label="New tasks are due at"
        />
      </SettingRow>
    {/if}
  </SettingsGroup>
{/if}
{#if books.length}
  <SettingsGroup title="Address books">
    {#each books as b (b.href)}
      <SettingRow label={b.name} toggle>
        <input
          type="checkbox"
          checked={b.visible}
          aria-label="Show {b.name}"
          onchange={(e) => attempt(commands.contactBookVisible(b.href, e.currentTarget.checked))}
        />
      </SettingRow>
    {/each}
  </SettingsGroup>
{/if}

{#if adding}
  <Modal onclose={() => (adding = false)}>
    <AccountForm
      onadded={() => {
        adding = false;
        void loadCollections();
      }}
      oncancel={() => (adding = false)}
    />
  </Modal>
{/if}

<style>
  .swatch {
    width: 10px;
    height: 10px;
    border-radius: 50%;
  }
</style>
