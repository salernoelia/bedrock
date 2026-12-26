// How accounts are named in the UI.

import type { Account_Serialize, AccountKind } from "./bindings";

export const ACCOUNT_KINDS: Record<AccountKind, string> = {
  nextcloud: "Nextcloud",
  opencloud: "OpenCloud",
  dav: "WebDAV",
};

/** The account's server without scheme and trailing slash. */
export const host = (a: Account_Serialize): string => a.server.replace(/^https?:\/\//, "").replace(/\/$/, "");
