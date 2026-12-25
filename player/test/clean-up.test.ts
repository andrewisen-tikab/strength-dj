import { expect, test } from "bun:test"

import { FTPError } from "basic-ftp"

import { MISSING, removeAll } from "../scripts/clean-up"

test("goes on where an earlier clean-up stopped", async () => {
  const there = new Set(["b", "c"])
  await removeAll(["a", "b", "c"], (path) =>
    there.delete(path)
      ? Promise.resolve()
      : Promise.reject(new FTPError({ code: MISSING, message: "550 No such file" })),
  )
  expect(there.size).toBe(0)
})

test("stops at any other problem", async () => {
  let error: unknown
  await removeAll(["a"], () => Promise.reject(new Error("Connection lost"))).catch((e: unknown) => {
    error = e
  })
  expect(error).toEqual(new Error("Connection lost"))
})
