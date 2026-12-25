import type { z } from "zod"

/** Reads a saved setting. Anything missing, broken or out of range gives the fallback. */
export function load<T>(key: string, schema: z.ZodType<T>, fallback: T): T {
  try {
    const saved: unknown = JSON.parse(localStorage.getItem(key) ?? "null")
    const parsed = schema.safeParse(saved)
    return parsed.success ? parsed.data : fallback
  } catch {
    return fallback // Not JSON, or storage is blocked.
  }
}

export function save(key: string, value: unknown) {
  try {
    localStorage.setItem(key, JSON.stringify(value))
  } catch {
    // Storage is blocked or full. The setting still holds until the page closes.
  }
}
