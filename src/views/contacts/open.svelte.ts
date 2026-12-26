// Request to open a contact in the contacts view, from anywhere (properties, editor).

import { attempt, confirm, openView } from "../../lib/app.svelte";
import { commands } from "../../lib/bindings";

export const contactRequest = $state({ href: null as string | null });

export function openContact(href: string): void {
  openView("contacts");
  contactRequest.href = href;
}

/** Opens the contact a name refers to (a property value, an `@` mention): the exact name, else the best match. */
export async function openPerson(name: string): Promise<void> {
  const found = await commands.contacts(name, null).catch(() => []);
  const exact = found.find((c) => c.full_name.toLowerCase() === name.toLowerCase()) ?? found[0];
  if (exact) openContact(exact.href);
}

/** Asks, then deletes: contacts have no trash. */
export async function deleteContact(href: string, name: string): Promise<boolean> {
  if (!(await confirm(`Delete ${name}?`, "Delete"))) return false;
  return (await attempt(commands.contactDelete(href))) !== undefined;
}
