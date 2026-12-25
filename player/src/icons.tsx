// Lucide icons (ISC licence)
import type { JSX } from "@solidjs/web"
const I = (props: { children: JSX.Element; class?: string }) => (
  <svg
    aria-hidden="true"
    class={props.class}
    width="24"
    height="24"
    viewBox="0 0 24 24"
    fill="none"
    stroke="currentColor"
    stroke-width="2"
    stroke-linecap="round"
    stroke-linejoin="round"
  >
    {props.children}
  </svg>
)
export const ChevronDown = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="m6 9 6 6 6-6" />
  </I>
)
export const ChevronLeft = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="m15 18-6-6 6-6" />
  </I>
)
export const Search = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="m21 21-4.34-4.34" /> <circle cx="11" cy="11" r="8" />
  </I>
)
export const Play = (p: { class?: string }) => (
  <I class={p.class}>
    <path
      fill="currentColor"
      d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z"
    />
  </I>
)
export const Pause = (p: { class?: string }) => (
  <I class={p.class}>
    <rect fill="currentColor" x="14" y="3" width="5" height="18" rx="1" />{" "}
    <rect fill="currentColor" x="5" y="3" width="5" height="18" rx="1" />
  </I>
)
export const Minus = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="M5 12h14" />
  </I>
)
export const Plus = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="M5 12h14" /> <path d="M12 5v14" />
  </I>
)
export const Undo2 = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="M9 14 4 9l5-5" /> <path d="M4 9h10.5a5.5 5.5 0 0 1 5.5 5.5 5.5 5.5 0 0 1-5.5 5.5H11" />
  </I>
)
export const Timer = (p: { class?: string }) => (
  <I class={p.class}>
    <line x1="10" x2="14" y1="2" y2="2" /> <line x1="12" x2="15" y1="14" y2="11" />{" "}
    <circle cx="12" cy="14" r="8" />
  </I>
)
export const Sort = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="m21 16-4 4-4-4" />
    <path d="M17 20V4" />
    <path d="m3 8 4-4 4 4" />
    <path d="M7 4v16" />
  </I>
)
export const Library = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="m16 6 4 14" />
    <path d="M12 6v14" />
    <path d="M8 8v12" />
    <path d="M4 4v16" />
  </I>
)
export const Bars = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="M2 10v3" />
    <path d="M6 6v11" />
    <path d="M10 3v18" />
    <path d="M14 8v7" />
    <path d="M18 5v13" />
    <path d="M22 10v3" />
  </I>
)
export const X = (p: { class?: string }) => (
  <I class={p.class}>
    <path d="M18 6 6 18" />
    <path d="m6 6 12 12" />
  </I>
)
