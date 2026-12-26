<script lang="ts">
  import { untrack } from "svelte";
  import {
    commands,
    events,
    type Calendar_Serialize,
    type Priority,
    type Reminder,
    type Task_Serialize,
  } from "../../lib/bindings";
  import { attempt } from "../../lib/app.svelte";
  import Modal from "../../lib/ui/Modal.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import Reminders from "./Reminders.svelte";
  import { listen } from "../../lib/listen";
  import { allTasks, fromInput, toInput } from "./cal";

  // The one task editor, opened from the task list, daily notes and anywhere else a task shows.
  interface Props {
    task: Task_Serialize;
    onclose: () => void;
  }
  let { task, onclose }: Props = $props();

  // The task as opened: the form starts from it, and it outlives the prop, which is gone once closed.
  // Callers key the editor by task.
  const start = untrack(() => task);
  const due = toInput(start.due);
  let form = $state({
    summary: start.summary,
    description: start.description ?? "",
    date: due.date,
    time: due.time,
    priority: start.priority as Priority,
    calendar: start.calendar,
    reminders: [...start.reminders] as Reminder[],
  });
  let lists = $state<Calendar_Serialize[]>([]);
  let subtasks = $state<Task_Serialize[]>([]);
  let subtask = $state("");

  async function load() {
    const cals = await commands.calCalendars().catch(() => []);
    lists = cals.filter((c) => c.components.includes("VTODO"));
    const all = allTasks(await commands.calTasks({ calendar: start.calendar, show_completed: true }).catch(() => null));
    subtasks = all.filter((t) => t.parent === start.uid);
  }

  $effect(() => {
    void load();
    return listen(events.calChanged, () => void load());
  });

  async function save() {
    onclose();
    const when = await fromInput(form.date, form.time);
    await attempt(
      commands.calTaskUpdate(start.href, [
        { field: "summary", value: form.summary },
        { field: "description", value: form.description },
        { field: "due", value: when },
        { field: "priority", value: form.priority },
        { field: "reminders", value: $state.snapshot(form.reminders) },
      ]),
    );
    if (form.calendar && form.calendar !== start.calendar) await attempt(commands.calMove(start.href, form.calendar));
  }

  async function addSubtask() {
    const summary = subtask.trim();
    if (!summary) return;
    subtask = "";
    await attempt(
      commands.calTaskCreate(start.calendar, [
        { field: "summary", value: summary },
        { field: "parent", value: start.uid },
      ]),
    );
  }

  async function remove() {
    onclose();
    await attempt(commands.calTaskDelete(start.href));
  }
</script>

<Modal onclose={save}>
  <div class="form">
    <input class="input large" bind:value={form.summary} placeholder="Title" aria-label="Title" />
    <textarea class="input" bind:value={form.description} placeholder="Notes" aria-label="Notes" rows="4"></textarea>
    <div class="form-row">
      <span>Due</span><input class="input" type="date" bind:value={form.date} aria-label="Due date" /><input
        class="input"
        type="time"
        bind:value={form.time}
        disabled={!form.date}
        aria-label="Due time"
      />
    </div>
    <div class="form-row"><span>Reminders</span><Reminders bind:reminders={form.reminders} /></div>
    <div class="form-row">
      <span>Priority</span>
      <select class="input" bind:value={form.priority} aria-label="Priority">
        <option value="none">None</option><option value="low">Low</option><option value="medium">Medium</option><option
          value="high"
        >
          High
        </option>
      </select>
    </div>
    <div class="form-row">
      <span>List</span>
      <select class="input" bind:value={form.calendar} aria-label="List">
        {#each lists as c (c.href)}<option value={c.href}>{c.name}</option>{/each}
      </select>
    </div>
    <div class="subtasks">
      {#each subtasks as c (c.href)}
        <Row label={c.summary || "Untitled"} done={c.completed}>
          {#snippet lead()}
            <input
              type="checkbox"
              checked={c.completed}
              aria-label="Complete {c.summary}"
              onchange={(e) => attempt(commands.calTaskComplete(c.href, e.currentTarget.checked))}
            />
          {/snippet}
        </Row>
      {/each}
      <input
        class="input"
        bind:value={subtask}
        placeholder="Add subtask"
        aria-label="Add subtask"
        enterkeyhint="done"
        onkeydown={(e) => {
          if (e.key !== "Enter" || e.isComposing) return;
          e.preventDefault();
          void addSubtask();
        }}
      />
    </div>
  </div>
  <div class="form-actions">
    <button class="btn danger" onclick={remove}>Delete</button>
    <button class="btn primary" onclick={save}>Done</button>
  </div>
</Modal>

<style>
  .subtasks {
    display: flex;
    flex-direction: column;
    gap: var(--space-1);
  }
</style>
