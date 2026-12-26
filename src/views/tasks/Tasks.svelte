<script lang="ts">
  import {
    commands,
    type Calendar_Serialize,
    type Task_Serialize,
    type TaskGroups_Serialize,
    type Priority,
  } from "../../lib/bindings";
  import { attempt, errorMessage } from "../../lib/app.svelte";
  import { separator, showMenu } from "../../lib/menu.svelte";
  import { allTasks, dueIn, hasCalendars, watchCalendars, whenLabel } from "./cal";
  import TaskEditor from "./TaskEditor.svelte";
  import ToolView from "../../lib/ui/ToolView.svelte";
  import Row from "../../lib/ui/Row.svelte";
  import ListHeading from "../../lib/ui/ListHeading.svelte";
  import EmptyState from "../../lib/ui/EmptyState.svelte";

  let groups = $state<TaskGroups_Serialize | null>(null);
  let calendars = $state<Calendar_Serialize[]>([]);
  let list = $state<string | null>(null);
  let showCompleted = $state(false);
  let draft = $state("");
  let editing = $state<Task_Serialize | null>(null);
  let error = $state("");

  const lists = $derived(calendars.filter((c) => c.components.includes("VTODO")));

  async function reload() {
    try {
      calendars = await commands.calCalendars();
      groups = await commands.calTasks({ calendar: list, show_completed: showCompleted });
      error = "";
    } catch (e) {
      error = errorMessage(e);
    }
  }

  $effect(() => watchCalendars(() => void reload()));
  $effect(() => {
    void list;
    void showCompleted;
    void reload();
  });

  const all = $derived(allTasks(groups));
  const children = (uid: string) => all.filter((t) => t.parent === uid);
  const sections = $derived(
    groups
      ? ([
          ["Overdue", groups.overdue],
          ["Today", groups.today],
          ["Upcoming", groups.upcoming],
          ["No date", groups.no_date],
          ["Completed", groups.completed],
        ] as const)
      : [],
  );

  async function add() {
    const summary = draft.trim();
    if (!summary) return;
    draft = "";
    await attempt(commands.calTaskCreate(list, [{ field: "summary", value: summary }]));
  }

  function setDue(t: Task_Serialize, days: number | null) {
    void dueIn(days, t.due).then((due) => attempt(commands.calTaskUpdate(t.href, [{ field: "due", value: due }])));
  }

  const PRIORITIES: [Priority, string][] = [
    ["high", "High priority"],
    ["medium", "Medium priority"],
    ["low", "Low priority"],
    ["none", "No priority"],
  ];

  function taskMenu(e: MouseEvent, t: Task_Serialize) {
    showMenu(e, [
      { label: "Edit", run: () => (editing = t) },
      {
        label: t.completed ? "Mark as not done" : "Mark as done",
        run: () => attempt(commands.calTaskComplete(t.href, !t.completed)),
      },
      separator,
      { label: "Due today", run: () => setDue(t, 0) },
      { label: "Due tomorrow", run: () => setDue(t, 1) },
      { label: "Due next week", run: () => setDue(t, 7) },
      { label: "No due date", disabled: !t.due, run: () => setDue(t, null) },
      separator,
      ...PRIORITIES.map(([p, label]) => ({
        label,
        disabled: t.priority === p,
        run: () => attempt(commands.calTaskUpdate(t.href, [{ field: "priority", value: p }])),
      })),
      separator,
      ...lists
        .filter((c) => c.href !== t.calendar)
        .map((c) => ({ label: `Move to ${c.name}`, run: () => attempt(commands.calMove(t.href, c.href)) })),
      separator,
      { label: "Delete", danger: true, run: () => attempt(commands.calTaskDelete(t.href)) },
    ]);
  }
</script>

<ToolView>
  {#snippet bar()}
    <select class="input grow" bind:value={list} aria-label="Task list">
      <option value={null}>All lists</option>
      {#each lists as c (c.href)}
        <option value={c.href}>{c.name}</option>
      {/each}
    </select>
    <label class="check"><input type="checkbox" bind:checked={showCompleted} /> Completed</label>
    <input
      class="input full"
      bind:value={draft}
      placeholder="Add task"
      aria-label="Add task"
      enterkeyhint="done"
      onkeydown={(e) => e.key === "Enter" && !e.isComposing && add()}
    />
  {/snippet}
  {#if error}
    <EmptyState message={error} tone="danger" />
  {:else if !hasCalendars()}
    <EmptyState message="Connect a calendar account in settings" />
  {:else if groups && all.length === 0}
    <EmptyState message="No tasks" />
  {/if}
  {#each sections as [title, items] (title)}
    {@const top = items.filter((t) => !t.parent || !all.some((p) => p.uid === t.parent))}
    {#if top.length}
      <ListHeading label={title} tone={title === "Overdue" ? "danger" : "default"} />
      {#each top as t (t.href)}
        {@render row(t, 0)}
      {/each}
    {/if}
  {/each}
</ToolView>

{#snippet row(t: Task_Serialize, depth: number)}
  <Row
    {depth}
    done={t.completed}
    meta={whenLabel(t.due) || undefined}
    title={t.summary}
    onclick={() => (editing = t)}
    oncontextmenu={(e) => taskMenu(e, t)}
  >
    {#snippet lead()}
      <input
        type="checkbox"
        checked={t.completed}
        aria-label="Complete {t.summary}"
        onchange={(e) => attempt(commands.calTaskComplete(t.href, e.currentTarget.checked))}
      />
    {/snippet}
    {#if t.priority === "high"}<span class="prio">!</span>{/if}
    {t.summary || "Untitled"}
  </Row>
  {#each children(t.uid) as c (c.href)}
    {@render row(c, depth + 1)}
  {/each}
{/snippet}

{#if editing}
  {#key editing.href}
    <TaskEditor task={editing} onclose={() => (editing = null)} />
  {/key}
{/if}

<style>
  .prio {
    color: var(--danger);
    font-weight: var(--weight-strong);
    margin-right: var(--space-1);
  }
</style>
