import mark from "../assets/bizkit.svg";
import { follow } from "../router";
import { SearchIcon } from "../ui/icons";
import { closeDrawer } from "./drawer";
import { setPaletteOpen } from "./Palette";

const isMac = /Mac|iPhone|iPad/.test(globalThis.navigator?.platform ?? "");
const SHORTCUT = isMac ? "⌘K" : "Ctrl K";

export function Brand() {
  return (
    <a class="brand" href="/" onClick={(e) => follow(e, "/")}>
      <img src={mark} alt="" width="24" height="24" />
      <span>bizkit</span>
    </a>
  );
}

export function SearchButton(props: { class: string }) {
  return (
    <button
      type="button"
      class={props.class}
      title="Search pages and actions"
      onClick={() => {
        closeDrawer(false);
        setPaletteOpen(true);
      }}
    >
      <span class="search-label">
        <SearchIcon aria-hidden="true" />
        Search
      </span>
      <span class="kbd">{SHORTCUT}</span>
    </button>
  );
}
