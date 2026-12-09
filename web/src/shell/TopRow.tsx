import { drawerOpen, openDrawer, registerMenuButton } from "./drawer";
import { Brand, SearchButton } from "./parts";

/** The slim row a phone shows in place of the sidebar: brand, the Menu button that opens the drawer, and Search. */
export function TopRow() {
  return (
    <header class="top-row">
      <Brand />
      <div class="top-row-end">
        <SearchButton class="quiet" />
        <button
          type="button"
          class="quiet"
          ref={(el) => registerMenuButton(el)}
          aria-expanded={drawerOpen() ? "true" : "false"}
          aria-controls="sidebar"
          onClick={openDrawer}
        >
          Menu
        </button>
      </div>
    </header>
  );
}
