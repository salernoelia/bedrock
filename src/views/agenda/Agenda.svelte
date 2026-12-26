<script lang="ts">
  import { commands, type Calendar_Serialize, type Day_Serialize, type Occurrence_Serialize } from "../../lib/bindings";
  import { attempt, errorMessage } from "../../lib/app.svelte";
  import { addDays, isoDate } from "../../lib/dates";
  import { raiseKeyboard } from "../../lib/keyboard.svelte";
  import { separator, showMenu } from "../../lib/menu.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import ListHeading from "../../lib/ui/ListHeading.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";
  import { dayLabel, hasCalendars, timeLabel, watchCalendars } from "../tasks/cal";
  import EventEditor from "./EventEditor.svelte";

  let days = $state<Day_Serialize[]>([]);
  let calendars = $state<Calendar_Serialize[]>([]);
  let span = $state(14);
  let editing = $state<{
    event: Occurrence_Serialize | null;
    occurrence?: Occurrence_Serialize["recurrence_id"];
  } | null>(null);
  let error = $state("");

  const eventCalendars = $derived(calendars.filter((c) => c.components.includes("VEVENT")));

  async function reload() {
    try {
      days = await commands.calEvents(isoDate(new Date()), addDays(span));
      calendars = await commands.calCalendars();
      error = "";
    } catch (e) {
      error = errorMessage(e);
    }
  }

  $effect(() => watchCalendars(() => void reload()));
  $effect(() => {
    void span;
    void reload();
  });

  function create() {
    raiseKeyboard();
    editing = { event: null };
  }

  // Recurring events are edited as a series.
  async function open(o: Occurrence_Serialize) {
    const event = o.recurrence_id ? await commands.calEvent(o.href).catch(() => o) : o;
    editing = { event, occurrence: o.recurrence_id };
  }

  function eventMenu(e: MouseEvent, o: Occurrence_Serialize) {
    const del = (one: boolean) => attempt(commands.calEventDelete(o.href, one ? o.recurrence_id : null));
    showMenu(e, [
      { label: "Edit", run: () => open(o) },
      { label: "Copy title", run: () => navigator.clipboard.writeText(o.summary) },
      separator,
      ...eventCalendars
        .filter((c) => c.href !== o.calendar)
        .map((c) => ({ label: `Move to ${c.name}`, run: () => attempt(commands.calMove(o.href, c.href)) })),
      separator,
      ...(o.recurrence_id
        ? [
            { label: "Delete this event", danger: true, run: () => del(true) },
            { label: "Delete all events in series", danger: true, run: () => del(false) },
          ]
        : [{ label: "Delete", danger: true, run: () => del(false) }]),
    ]);
  }
</script>

<ToolView align="end">
  {#snippet bar()}
    <button class="btn" onclick={create}>New event</button>
  {/snippet}
  {#if error}
    <EmptyState message={error} tone="danger" />
  {:else if !hasCalendars()}
    <EmptyState message="Connect a calendar account in settings" />
  {:else if days.length === 0}
    <EmptyState message="Nothing scheduled" />
  {/if}
  {#each days as d (d.date)}
    <ListHeading label={dayLabel(d.date)} />
    {#each d.occurrences as o (o.href + JSON.stringify(o.recurrence_id))}
      <Row
        prefix={o.all_day ? "All day" : timeLabel(o.start)}
        label={o.summary || "Untitled"}
        meta={o.location ?? undefined}
        title={o.location ? `${o.summary}, ${o.location}` : o.summary}
        onclick={() => open(o)}
        oncontextmenu={(e) => eventMenu(e, o)}
      />
    {/each}
  {/each}
  <button class="btn ghost compact more" onclick={() => (span += 14)}>Show more days</button>
</ToolView>

{#if editing}
  <EventEditor {...editing} calendars={eventCalendars} onclose={() => (editing = null)} />
{/if}

<style>
  .more {
    margin-top: var(--space-2);
  }
</style>
