/*
 * Every icon the app draws, by the role it plays: the map in .hive/designs/2026-12-10-bizkit-icons.md.
 * Each is its own Lucide module, so a build keeps only the icons in use. Size and stroke come from the
 * LucideProvider in main.tsx. Icons are decoration: pass aria-hidden and let the control carry the name.
 * Pass `class` as a string; Lucide drops Solid's object form.
 */
export { default as DisclosureIcon } from "@lucide/solid/icons/chevron-down";
export { default as MoreIcon } from "@lucide/solid/icons/ellipsis";
export { default as CloseIcon } from "@lucide/solid/icons/x";
export { default as CopyIcon } from "@lucide/solid/icons/copy";
export { default as OkIcon } from "@lucide/solid/icons/circle-check";
export { default as ErrorIcon } from "@lucide/solid/icons/circle-exclamation-point";
export { default as InfoIcon } from "@lucide/solid/icons/info";
