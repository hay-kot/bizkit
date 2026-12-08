import { location, navigate } from "../../router";
import type { SettingsTab } from "./tabsModel";

/** Shows another tab without adding a history entry for each one. */
export function replaceTab(tab: SettingsTab) {
  navigate(`${location().path}?tab=${tab}`, { replace: true });
}
