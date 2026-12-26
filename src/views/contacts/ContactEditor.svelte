<script lang="ts">
  import { untrack } from "svelte";
  import {
    commands,
    type Contact_Serialize,
    type ContactField_Serialize,
    type TypedValue,
    type Address,
  } from "../../lib/bindings";
  import { attempt } from "../../lib/app.svelte";
  import { deleteContact } from "./open.svelte";
  import Modal from "../../lib/ui/Modal.svelte";

  interface Props {
    href: string | null;
    onclose: () => void;
  }
  let { href: given, onclose }: Props = $props();
  // Kept, because the prop is gone once the editor has closed and the save still needs it.
  const href = untrack(() => given);

  let original = $state<Contact_Serialize | null>(null);
  let form = $state({
    fullName: "",
    org: "",
    title: "",
    emails: [] as TypedValue[],
    phones: [] as TypedValue[],
    addresses: [] as Address[],
    birthday: "",
    url: "",
    note: "",
    groups: "",
  });

  $effect(() => {
    if (!href) return;
    void commands.contact(href).then((c) => {
      original = c;
      form = {
        fullName: c.full_name,
        org: c.org ?? "",
        title: c.title ?? "",
        emails: c.emails.map((e) => ({ ...e })),
        phones: c.phones.map((p) => ({ ...p })),
        addresses: c.addresses.map((a) => ({ ...a })),
        birthday: c.birthday
          ? `${c.birthday.year ?? 1604}-${String(c.birthday.month).padStart(2, "0")}-${String(c.birthday.day).padStart(2, "0")}`
          : "",
        url: c.url ?? "",
        note: c.note ?? "",
        groups: c.groups.join(", "),
      };
    });
  });

  // An empty date field shows today's date in WebKit, which reads as a birthday; it appears only once asked for.
  let addingBirthday = $state(false);

  const kinds = ["home", "work", "cell", "other"];
  const clean = (list: TypedValue[]) =>
    list.filter((v) => v.value.trim()).map((v) => ({ value: v.value.trim(), types: v.types }));

  function fields(): ContactField_Serialize[] {
    const [y, m, d] = form.birthday.split("-").map(Number);
    return [
      { field: "fullName", value: form.fullName.trim() },
      { field: "org", value: form.org },
      { field: "title", value: form.title },
      { field: "emails", value: clean(form.emails) },
      { field: "phones", value: clean(form.phones) },
      { field: "addresses", value: form.addresses.filter((a) => a.street || a.locality || a.country) },
      {
        field: "birthday",
        value: form.birthday && m && d ? { year: y === 1604 ? null : (y ?? null), month: m, day: d } : null,
      },
      { field: "url", value: form.url },
      { field: "note", value: form.note },
      {
        field: "groups",
        value: form.groups
          .split(",")
          .map((g) => g.trim())
          .filter(Boolean),
      },
    ];
  }

  async function save() {
    onclose();
    if (!form.fullName.trim()) return;
    if (href) await attempt(commands.contactUpdate(href, fields()));
    else await attempt(commands.contactCreate(null, fields()));
  }

  async function remove() {
    if (href && original && (await deleteContact(href, original.full_name))) onclose();
  }
</script>

<Modal onclose={save}>
  <div class="form">
    <input class="input large" bind:value={form.fullName} placeholder="Name" aria-label="Name" />
    <div class="form-row"><span>Organization</span><input class="input grow" bind:value={form.org} /></div>
    <div class="form-row"><span>Title</span><input class="input grow" bind:value={form.title} /></div>
    {#each [["Email", "emails"], ["Phone", "phones"]] as const as [label, key] (key)}
      {#each form[key] as v, i (i)}
        <div class="form-row">
          <span>{i === 0 ? label : ""}</span>
          <select class="input kind" bind:value={v.types[0]} aria-label="{label} type">
            {#each kinds as k (k)}<option value={k}>{k}</option>{/each}
          </select>
          <input class="input grow" bind:value={v.value} aria-label={label} type={key === "emails" ? "email" : "tel"} />
        </div>
      {/each}
      <div class="form-row">
        <span>{form[key].length ? "" : label}</span><button
          class="btn ghost"
          onclick={() => form[key].push({ value: "", types: ["home"] })}
        >
          Add {label.toLowerCase()}
        </button>
      </div>
    {/each}
    {#each form.addresses as a, i (i)}
      <div class="form-row">
        <span>{i === 0 ? "Address" : ""}</span><input class="input grow" bind:value={a.street} placeholder="Street" />
      </div>
      <div class="form-row">
        <span></span><input class="input" bind:value={a.postal_code} placeholder="Postal code" /><input
          class="input grow"
          bind:value={a.locality}
          placeholder="City"
        />
      </div>
      <div class="form-row">
        <span></span><input class="input grow" bind:value={a.region} placeholder="Region" /><input
          class="input grow"
          bind:value={a.country}
          placeholder="Country"
        />
      </div>
    {/each}
    <div class="form-row">
      <span>{form.addresses.length ? "" : "Address"}</span>
      <button
        class="btn ghost"
        onclick={() =>
          form.addresses.push({
            types: ["home"],
            po_box: "",
            extended: "",
            street: "",
            locality: "",
            region: "",
            postal_code: "",
            country: "",
          })}
      >
        Add address
      </button>
    </div>
    <div class="form-row">
      <span>Birthday</span>
      {#if form.birthday || addingBirthday}
        <input class="input" type="date" bind:value={form.birthday} aria-label="Birthday" />
        <button
          class="btn ghost"
          onclick={() => {
            form.birthday = "";
            addingBirthday = false;
          }}
        >
          Remove
        </button>
      {:else}
        <button class="btn ghost" onclick={() => (addingBirthday = true)}>Add birthday</button>
      {/if}
    </div>
    <div class="form-row"><span>Website</span><input class="input grow" bind:value={form.url} /></div>
    <div class="form-row">
      <span>Groups</span><input class="input grow" bind:value={form.groups} placeholder="Comma separated" />
    </div>
    <textarea class="input" bind:value={form.note} placeholder="Notes" rows="3" aria-label="Notes"></textarea>
  </div>
  <div class="form-actions">
    {#if href}<button class="btn danger" onclick={remove}>Delete</button>{:else}<button class="btn" onclick={onclose}>
        Cancel
      </button>{/if}
    <button class="btn primary" onclick={save}>Done</button>
  </div>
</Modal>

<style>
  .grow {
    flex: 1;
  }
  .kind {
    width: 96px;
  }
</style>
