<script lang="ts">
  import { untrack } from "svelte";
  import {
    commands,
    type Calendar_Serialize,
    type EventField_Serialize,
    type Occurrence_Serialize,
    type Repeat,
    type Reminder,
  } from "../../lib/bindings";
  import { attempt } from "../../lib/app.svelte";
  import { addDays, isoDate, isoTime } from "../../lib/dates";
  import Modal from "../../lib/ui/Modal.svelte";
  import Reminders from "../tasks/Reminders.svelte";
  import { fromInput, toInput } from "../tasks/cal";

  interface Props {
    /** The event to edit, a recurring one as its series; `null` creates one. */
    event: Occurrence_Serialize | null;
    /** The occurrence it was opened from, which can be deleted on its own. */
    occurrence?: Occurrence_Serialize["recurrence_id"];
    calendars: Calendar_Serialize[];
    onclose: () => void;
  }
  let { event, occurrence = null, calendars, onclose }: Props = $props();

  // The event as opened: the form starts from it, and it outlives the prop, which is gone once closed.
  const opened = untrack(() => event);
  let form = $state(untrack(() => (opened ? existing(opened) : blank())));

  /** The next full hour, for half an hour. */
  function blank() {
    const start = new Date();
    start.setHours(start.getHours() + 1, 0, 0, 0);
    const end = new Date(start.getTime() + 30 * 60000);
    return {
      summary: "",
      allDay: false,
      startDate: isoDate(start),
      startTime: isoTime(start),
      endDate: isoDate(end),
      endTime: isoTime(end),
      calendar: calendars[0]?.href ?? "",
      location: "",
      description: "",
      repeat: "none" as Repeat,
      reminders: [{ kind: "before", minutes: 15 }] as Reminder[],
    };
  }

  function existing(e: Occurrence_Serialize) {
    const start = toInput(e.start);
    const end = toInput(e.end);
    return {
      summary: e.summary,
      allDay: e.all_day,
      startDate: start.date,
      startTime: start.time,
      // Calendars store the day after the last one.
      endDate: e.all_day && end.date ? addDays(-1, end.date) : end.date,
      endTime: end.time,
      calendar: e.calendar,
      location: e.location ?? "",
      description: e.description ?? "",
      repeat: e.repeat,
      reminders: [...e.reminders],
    };
  }

  /** An event never ends before the day it starts. */
  function startMoved() {
    if (form.endDate && form.endDate < form.startDate) form.endDate = form.startDate;
  }

  async function fields(): Promise<EventField_Serialize[] | null> {
    const start = await fromInput(form.startDate, form.allDay ? "" : form.startTime);
    if (!start) return null;
    const last = form.endDate || form.startDate;
    const end = form.allDay ? await fromInput(addDays(1, last), "") : await fromInput(last, form.endTime);
    const out: EventField_Serialize[] = [
      { field: "summary", value: form.summary },
      { field: "start", value: start },
      { field: "end", value: end },
      { field: "location", value: form.location },
      { field: "description", value: form.description },
      { field: "reminders", value: $state.snapshot(form.reminders) },
    ];
    if (form.repeat !== "custom") out.push({ field: "repeat", value: form.repeat });
    return out;
  }

  async function save() {
    onclose();
    const values = await fields();
    if (!values) return;
    if (!opened) {
      if (form.summary.trim()) await attempt(commands.calEventCreate(form.calendar || null, values));
      return;
    }
    await attempt(commands.calEventUpdate(opened.href, values));
    if (form.calendar && form.calendar !== opened.calendar) await attempt(commands.calMove(opened.href, form.calendar));
  }

  function remove(only: Occurrence_Serialize["recurrence_id"]) {
    onclose();
    if (opened) void attempt(commands.calEventDelete(opened.href, only));
  }
</script>

<Modal onclose={save}>
  <div class="form">
    <input class="input large" bind:value={form.summary} placeholder="Title" aria-label="Title" />
    <label class="form-row"><span>All day</span><input type="checkbox" bind:checked={form.allDay} /></label>
    <div class="form-row">
      <span>Starts</span>
      <input class="input" type="date" bind:value={form.startDate} onchange={startMoved} aria-label="Start date" />
      {#if !form.allDay}<input class="input" type="time" bind:value={form.startTime} aria-label="Start time" />{/if}
    </div>
    <div class="form-row">
      <span>Ends</span>
      <input class="input" type="date" bind:value={form.endDate} min={form.startDate} aria-label="End date" />
      {#if !form.allDay}<input class="input" type="time" bind:value={form.endTime} aria-label="End time" />{/if}
    </div>
    <div class="form-row">
      <span>Repeat</span>
      <select class="input" bind:value={form.repeat} aria-label="Repeat">
        <option value="none">Never</option>
        <option value="daily">Daily</option>
        <option value="weekly">Weekly</option>
        <option value="monthly">Monthly</option>
        <option value="yearly">Yearly</option>
        {#if form.repeat === "custom"}<option value="custom">Custom</option>{/if}
      </select>
    </div>
    <div class="form-row"><span>Reminders</span><Reminders bind:reminders={form.reminders} /></div>
    <div class="form-row">
      <span>Calendar</span>
      <select class="input" bind:value={form.calendar} aria-label="Calendar">
        {#each calendars as c (c.href)}<option value={c.href}>{c.name}</option>{/each}
      </select>
    </div>
    <input class="input" bind:value={form.location} placeholder="Location" aria-label="Location" />
    <textarea class="input" bind:value={form.description} placeholder="Notes" aria-label="Notes" rows="3"></textarea>
  </div>
  <div class="form-actions">
    {#if event}
      <span>
        {#if occurrence}<button class="btn danger" onclick={() => remove(occurrence)}>Delete this event</button>{/if}
        <button class="btn danger" onclick={() => remove(null)}>{occurrence ? "Delete all" : "Delete"}</button>
      </span>
    {:else}
      <button class="btn" onclick={onclose}>Cancel</button>
    {/if}
    <button class="btn primary" onclick={save}>Done</button>
  </div>
</Modal>
