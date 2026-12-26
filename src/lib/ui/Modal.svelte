<script lang="ts">
  import { onMount, type Snippet } from "svelte";
  import X from "@lucide/svelte/icons/x";
  import { app } from "../app.svelte";
  import { keyboardRaised, mayFocus } from "../keyboard.svelte";
  import IconButton from "./IconButton.svelte";

  interface Props {
    children: Snippet;
    onclose: () => void;
    wide?: boolean;
    /** False when the dialog must be answered (first run); hides the phone close button. */
    closable?: boolean;
    /** A short question: stays a small dialog on phones instead of filling the screen. */
    compact?: boolean;
  }
  let { children, onclose, wide = false, closable = true, compact = false }: Props = $props();
  let panel: HTMLDivElement | undefined = $state();

  // Focus is the dialog's: it starts on the first field, Tab cycles inside, Enter in a single-line
  // field presses the primary action, and closing gives focus back to where it was.
  const TEXT_FIELDS =
    'input:not([type="checkbox"]):not([type="radio"]):not([type="color"]):not([type="button"]):not([disabled]), textarea:not([disabled]), select:not([disabled])';
  const FOCUSABLE =
    'a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])';
  const SINGLE_LINE_SKIP = new Set(["checkbox", "radio", "button", "submit", "reset", "color", "file", "range"]);

  const topmost = () => {
    const dialogs = document.querySelectorAll("[data-modal]");
    return dialogs[dialogs.length - 1] === panel;
  };
  const visible = (el: HTMLElement) => el.getClientRects().length > 0;
  const focusables = () =>
    panel ? [...panel.querySelectorAll<HTMLElement>(FOCUSABLE)].filter((el) => el.tabIndex >= 0 && visible(el)) : [];

  // Selects the field's text; a value that arrives a moment later (loaded data) is selected too,
  // unless the user has started typing or clicking.
  function focusField(el: HTMLElement) {
    el.focus({ preventScroll: true });
    if (!(el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement)) return;
    const field = el;
    if (field.value) {
      field.select();
      return;
    }
    let touched = false;
    const stop = () => (touched = true);
    field.addEventListener("keydown", stop, { once: true });
    field.addEventListener("input", stop, { once: true });
    field.addEventListener("pointerdown", stop, { once: true });
    const until = performance.now() + 1000;
    const poll = () => {
      if (touched || document.activeElement !== field) return;
      if (field.value) field.select();
      else if (performance.now() < until) requestAnimationFrame(poll);
    };
    requestAnimationFrame(poll);
  }

  onMount(() => {
    // The keyboard proxy is no place to return to: it would raise the keyboard again on close.
    const previous = document.activeElement instanceof HTMLElement && !keyboardRaised() ? document.activeElement : null;
    app.modals++;
    const first = mayFocus() ? [...(panel?.querySelectorAll<HTMLElement>(TEXT_FIELDS) ?? [])].find(visible) : undefined;
    if (first) focusField(first);
    else panel?.focus({ preventScroll: true });
    return () => {
      app.modals--;
      // Give focus back only if nothing else (another dialog, the editor) has taken it.
      const now = document.activeElement;
      const free = !now || now === document.body || (panel?.contains(now) ?? false);
      if (free && previous?.isConnected) previous.focus({ preventScroll: true });
    };
  });

  function keydownCapture(e: KeyboardEvent) {
    // Escape closes the topmost dialog wherever focus is. A hotkey being recorded owns Escape.
    if (e.key !== "Escape" || e.defaultPrevented || document.body.hasAttribute("data-recording")) return;
    if (!topmost()) return;
    e.preventDefault();
    e.stopPropagation();
    onclose();
  }

  function keydown(e: KeyboardEvent) {
    if (!panel || !topmost() || e.defaultPrevented || document.body.hasAttribute("data-recording")) return;
    if (e.key === "Tab") {
      const list = focusables();
      const first = list[0];
      const last = list[list.length - 1];
      if (!first || !last) return;
      const inside = panel.contains(document.activeElement);
      if (!inside || (e.shiftKey && document.activeElement === first)) {
        e.preventDefault();
        (e.shiftKey ? last : first).focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first.focus();
      }
      return;
    }
    // Fields that handle Enter themselves (pickers, autocompletes, chip inputs) prevent the default.
    if (e.key !== "Enter" || e.isComposing || e.shiftKey || e.altKey || e.ctrlKey || e.metaKey) return;
    const target = e.target;
    if (!(target instanceof HTMLInputElement) || SINGLE_LINE_SKIP.has(target.type) || !panel.contains(target)) return;
    const primary = panel.querySelector<HTMLButtonElement>(":scope > .form-actions .btn.primary:not([disabled])");
    if (!primary) return;
    e.preventDefault();
    primary.click();
  }
</script>

<svelte:window onkeydowncapture={keydownCapture} onkeydown={keydown} />

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div
  class="scrim"
  class:phone={app.phone && !compact}
  class:compact
  onmousedown={(e) => e.target === e.currentTarget && onclose()}
>
  <div class="panel" class:wide role="dialog" aria-modal="true" tabindex="-1" data-modal bind:this={panel}>
    {#if app.phone && closable && !compact}
      <!-- Full-screen on phones: no scrim to tap and no Escape key, so the sheet carries its own close. -->
      <div class="sheet-bar"><IconButton icon={X} label="Close" onclick={onclose} /></div>
    {/if}
    {@render children()}
  </div>
</div>

<style>
  .scrim {
    position: fixed;
    inset: 0;
    z-index: 50;
    background: var(--scrim);
    display: flex;
    justify-content: center;
    align-items: flex-start;
    padding-top: 12vh;
  }
  .panel {
    width: min(600px, calc(100vw - var(--space-8)));
    max-height: 72vh;
    display: flex;
    flex-direction: column;
    background: var(--bg-raised);
    border: var(--border) solid var(--border-color);
    border-radius: var(--radius-surface);
    box-shadow: var(--shadow);
    overflow: hidden;
  }
  .panel:focus {
    outline: none;
  }
  .panel.wide {
    width: min(900px, calc(100vw - var(--space-8)));
    height: 75vh;
    max-height: none;
    background: var(--bg-secondary);
  }
  .phone {
    padding: calc(var(--safe-top) + var(--space-2)) 0 0;
    align-items: stretch;
  }
  .phone .panel {
    width: 100%;
    max-height: none;
    height: 100%;
    border: none;
    border-radius: var(--radius-surface) var(--radius-surface) 0 0;
    padding-bottom: max(var(--safe-bottom), var(--keyboard-height));
    animation: rise var(--motion-sheet) ease-out;
  }
  .compact {
    padding: var(--safe-top) 0 var(--keyboard-height);
    align-items: center;
    transition: padding-bottom var(--keyboard-duration) ease-out;
  }
  .compact .panel {
    width: min(400px, calc(100vw - var(--space-8)));
  }
  /* A search field is the sheet's own top row; the close button sits at its end. */
  .phone .panel:has(> :global(.query)) .sheet-bar {
    position: absolute;
    right: 0;
    height: var(--bar);
    align-items: center;
    padding-top: 0;
    z-index: 1;
  }
  .phone .panel > :global(.query) {
    padding-right: calc(var(--control) + var(--space-3));
  }
  .sheet-bar {
    flex: none;
    display: flex;
    justify-content: flex-end;
    padding: var(--space-1) var(--space-2) 0;
  }
  @keyframes rise {
    from {
      transform: translateY(24px);
    }
  }
</style>
