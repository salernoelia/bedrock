// Context menus: one at a time, positioned at the pointer. Replaces the webview's own menu everywhere.

export type MenuItem =
  { label: string; run: () => unknown; danger?: boolean; disabled?: boolean } | { separator: true };

export const menu = $state({ open: false, x: 0, y: 0, items: [] as MenuItem[] });

export const separator: MenuItem = { separator: true };

export function showMenu(e: MouseEvent, items: MenuItem[]): void {
  e.preventDefault();
  e.stopPropagation();
  // Drop leading, trailing and doubled separators left by conditional items.
  const clean = items.filter(
    (it, i, all) => !("separator" in it) || (i > 0 && i < all.length - 1 && !("separator" in (all[i - 1] as MenuItem))),
  );
  menu.items = clean;
  menu.x = e.clientX;
  menu.y = e.clientY;
  menu.open = true;
}

export function closeMenu(): void {
  menu.open = false;
}
