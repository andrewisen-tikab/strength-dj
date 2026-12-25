import { expect, test } from "bun:test"

import { isOther } from "../src/update"

const page = (script: string) => `<script type="module" src="./assets/${script}"></script>`

test("only another build of the Player counts as a new version", () => {
  expect(isOther(page("index-new.js"), "index-old.js")).toBe(true)
  expect(isOther(page("index-old.js"), "index-old.js")).toBe(false)
  expect(isOther("<h1>Sign in to the gym's Wi-Fi</h1>", "index-old.js")).toBe(false)
})
