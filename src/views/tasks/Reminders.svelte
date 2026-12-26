<script lang="ts">
  import X from "@lucide/svelte/icons/x";
  import type { Reminder } from "../../lib/bindings";

  let { reminders = $bindable() }: { reminders: Reminder[] } = $props();

  const PRESETS: Array<[number, string]> = [
    [0, "At time"],
    [5, "5 minutes before"],
    [15, "15 minutes before"],
    [30, "30 minutes before"],
    [60, "1 hour before"],
    [120, "2 hours before"],
    [1440, "1 day before"],
    [2880, "2 days before"],
    [10080, "1 week before"],
  ];
  const fmt = new Intl.DateTimeFormat(undefined, { dateStyle: "medium", timeStyle: "short" });

  function describe(r: Reminder): string {
    if (r.kind === "at") return fmt.format(new Date(r.at));
    const preset = PRESETS.find(([m]) => m === r.minutes);
    if (preset) return preset[1];
    return r.minutes < 0 ? `${-r.minutes} minutes after` : `${r.minutes} minutes before`;
  }

  function add(value: string) {
    if (!value) return;
    const minutes = Number(value);
    if (!reminders.some((r) => r.kind === "before" && r.minutes === minutes))
      reminders = [...reminders, { kind: "before", minutes }];
  }
</script>

<div class="reminders">
  {#each reminders as r, i (i)}
    <span class="chip">
      <span class="chip-label">{describe(r)}</span>
      <button
        class="chip-remove"
        aria-label="Remove reminder"
        onclick={() => (reminders = reminders.filter((_, j) => j !== i))}
      >
        <X size={12} />
      </button>
    </span>
  {/each}
  <select
    class="input add"
    aria-label="Add reminder"
    value=""
    onchange={(e) => (add(e.currentTarget.value), (e.currentTarget.value = ""))}
  >
    <option value="">Add reminder</option>
    {#each PRESETS as [m, label] (m)}<option value={m}>{label}</option>{/each}
  </select>
</div>

<style>
  .reminders {
    display: flex;
    flex-wrap: wrap;
    gap: var(--space-2);
    align-items: center;
    flex: 1 1 auto;
    min-width: 0;
    min-height: var(--control);
  }
  .add {
    width: auto;
  }
</style>
