/*
 * Every icon the app draws, by the role it plays: the map in .hive/designs/2026-12-10-bizkit-icons.md.
 * Each is its own Lucide module, so a build keeps only the icons in use. Size and stroke come from the
 * LucideProvider in main.tsx. Icons are decoration: pass aria-hidden and let the control carry the name.
 * Pass `class` as a string; Lucide drops Solid's object form.
 */
import type { LucideProps } from "@lucide/solid";
import FeedIcon from "@lucide/solid/icons/rss";
import FeedsIcon from "@lucide/solid/icons/webhook";
import FormsIcon from "@lucide/solid/icons/clipboard-list";
import ProjectsIcon from "@lucide/solid/icons/folders";
import ScriptsIcon from "@lucide/solid/icons/file-code";
import SecretsIcon from "@lucide/solid/icons/key-round";
import SettingsIcon from "@lucide/solid/icons/settings";
import type { Component } from "solid-js";
import type { ModuleIcon } from "../modules/types";

export type Icon = Component<LucideProps>;

export { FeedIcon, FeedsIcon, FormsIcon, ProjectsIcon, ScriptsIcon, SecretsIcon, SettingsIcon };
export { default as AccountIcon } from "@lucide/solid/icons/circle-user-round";
export { default as AddIcon } from "@lucide/solid/icons/plus";
export { default as CloseIcon } from "@lucide/solid/icons/x";
export { default as ConsumeIcon } from "@lucide/solid/icons/download";
export { default as CopyIcon } from "@lucide/solid/icons/copy";
export { default as DeleteIcon } from "@lucide/solid/icons/trash";
export { default as DisclosureIcon } from "@lucide/solid/icons/chevron-down";
export { default as EditIcon } from "@lucide/solid/icons/pencil";
export { default as EmbedIcon } from "@lucide/solid/icons/code-xml";
export { default as EmptySlotIcon } from "@lucide/solid/icons/plug";
export { default as ErrorIcon } from "@lucide/solid/icons/circle-exclamation-point";
export { default as EventsIcon } from "@lucide/solid/icons/list";
export { default as FieldsIcon } from "@lucide/solid/icons/text-cursor-input";
export { default as InboxIcon } from "@lucide/solid/icons/inbox";
export { default as InfoIcon } from "@lucide/solid/icons/info";
export { default as MoreIcon } from "@lucide/solid/icons/ellipsis";
export { default as OkIcon } from "@lucide/solid/icons/circle-check";
export { default as RejectionsIcon } from "@lucide/solid/icons/ban";
export { default as ReplaceIcon } from "@lucide/solid/icons/pen-line";
export { default as SearchIcon } from "@lucide/solid/icons/search";
export { default as SetupIcon } from "@lucide/solid/icons/wrench";
export { default as SwitcherIcon } from "@lucide/solid/icons/chevrons-up-down";

/** The icon for each name the module registry uses on nav links and entity tabs. */
export const moduleIcons: Record<ModuleIcon, Icon> = {
  projects: ProjectsIcon,
  settings: SettingsIcon,
  secrets: SecretsIcon,
  forms: FormsIcon,
  feeds: FeedsIcon,
  scripts: ScriptsIcon,
  feed: FeedIcon,
};
