<script lang="ts">
  import { commands, events, type Task_Serialize } from "../../lib/bindings";
  import { attempt } from "../../lib/app.svelte";
  import TaskEditor from "../tasks/TaskEditor.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import { isoDate } from "../../lib/dates";
  import { listen } from "../../lib/listen";
  import { timeLabel, whenLabel } from "../tasks/cal";

  // A daily note lists the open tasks of its day between the properties and the text. The core
  // decides what counts as a daily note and which tasks belong to its day.
  interface Props {
    path: string;
  }
  let { path }: Props = $props();

  // `null`: not a daily note (or no calendar account), so nothing shows.
  let tasks = $state<Task_Serialize[] | null>(null);
  let draft = $state("");
  let editing = $state<Task_Serialize | null>(null);
  // Ticked here: kept on screen, struck through, until the note closes, so a tick never makes rows jump.
  const ticked = new Map<string, Task_Serialize>();

  async function load() {
    const open = await commands.calDayTasks(path).catch(() => null);
    if (!open) {
      tasks = null;
      return;
    }
    const kept = [...ticked.values()].filter((t) => !open.some((o) => o.href === t.href));
    tasks = [...open, ...kept];
  }

  $effect(() => {
    void path;
    void load();
    return listen(events.calChanged, () => void load());
  });

  async function toggle(t: Task_Serialize, done: boolean) {
    if (done) ticked.set(t.href, { ...t, completed: true });
    else ticked.delete(t.href);
    tasks = (tasks ?? []).map((x) => (x.href === t.href ? { ...x, completed: done } : x));
    await attempt(commands.calTaskComplete(t.href, done));
  }

  // Due later today on today's note, at the default time on another day's; the core decides.
  async function add() {
    const summary = draft.trim();
    if (!summary) return;
    draft = "";
    await attempt(commands.calDayTaskCreate(path, summary));
  }

  // Overdue tasks name their day; tasks of the day itself only need the time.
  const meta = (t: Task_Serialize) => {
    const due = t.due;
    if (!due) return undefined;
    const day = due.kind === "date" ? due.date : due.at.slice(0, 10);
    return (day < isoDate(new Date()) ? whenLabel(due) : timeLabel(due)) || undefined;
  };
</script>

{#if tasks}
  <section class="day-tasks note-panel" aria-label="Tasks for this day">
    {#each tasks as t (t.href)}
      <Row
        label={t.summary || "Untitled"}
        title={t.summary}
        done={t.completed}
        meta={meta(t)}
        onclick={() => (editing = t)}
      >
        {#snippet lead()}
          <input
            type="checkbox"
            checked={t.completed}
            aria-label="Complete {t.summary}"
            onchange={(e) => toggle(t, e.currentTarget.checked)}
          />
        {/snippet}
      </Row>
    {/each}
    <input
      class="input compact add"
      bind:value={draft}
      placeholder="Add task"
      aria-label="Add task for this day"
      enterkeyhint="done"
      onkeydown={(e) => {
        if (e.key !== "Enter" || e.isComposing) return;
        e.preventDefault();
        void add();
      }}
    />
  </section>
{/if}

{#if editing}
  {#key editing.href}
    <TaskEditor task={editing} onclose={() => (editing = null)} />
  {/key}
{/if}

<style>
  /* Same column and rule as the properties above, so the two read as one header. */
  .day-tasks {
    display: flex;
    flex-direction: column;
    padding: var(--space-2) 0;
    border-bottom: var(--border) solid var(--border-color);
  }
  /* Borderless until focused, like the property fields, so an empty day is one quiet line. */
  .add {
    margin: 2px 0 0;
    border-color: transparent;
    background: transparent;
  }
  .add:hover {
    border-color: transparent;
  }
  .add:focus {
    background: var(--bg-field);
    border-color: var(--accent);
  }
</style>
