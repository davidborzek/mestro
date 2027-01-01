// the browser tab / window title: "<page> · <player>", so several
// players (or the remote next to the settings) are told apart in
// the tab strip and the app switcher. Pure — App.svelte feeds it.

export type TitleParts = {
  // the page's own name ("Remote", "Settings", "Wi-Fi", a section)
  page: string;
  // the player's name; empty before the handshake
  player: string;
};

// "mestro" alone until there is something to say
export const APP_NAME = "mestro";

export function pageTitle({ page, player }: TitleParts): string {
  const parts = [page.trim(), player.trim()].filter((part) => part !== "");
  return parts.length === 0 ? APP_NAME : parts.join(" · ");
}
