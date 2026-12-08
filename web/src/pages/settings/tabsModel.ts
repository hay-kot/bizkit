export type SettingsTab = "general" | "members" | "invites" | "tokens" | "features";

export const SETTINGS_TABS: { id: SettingsTab; label: string }[] = [
  { id: "general", label: "General" },
  { id: "members", label: "Members" },
  { id: "invites", label: "Invites" },
  { id: "tokens", label: "API tokens" },
  { id: "features", label: "Features" },
];

/** The tab a `?tab=` names; General for nothing or something unknown. */
export function settingsTab(value: string | null | undefined): SettingsTab {
  return SETTINGS_TABS.find((tab) => tab.id === value)?.id ?? "general";
}
