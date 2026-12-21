import assert from "node:assert/strict"
import test from "node:test"
import { cutExample, read } from "../src/lib/repository.ts"

test("the byte view shows the raw fixture and the declared UTF-8 adaptation", () => {
  const { cells, byte, character } = cutExample()
  const recipe = read("buildins/cut/tests/cases.toml").split("\n\n").find(block => block.includes('name = "tsv_b8"'))
  assert.ok(recipe?.includes('expected_stdout = "utf8-lossy"'))
  assert.deepEqual(cells.slice(7, 9), ["c3", "a9"])
  assert.equal(byte.hex, cells[7])
  assert.equal(byte.expected, "ef bf bd")
  assert.equal(byte.output, "\uFFFD")
  assert.equal(character.hex, cells.slice(7, 9).join(" "))
  assert.equal(character.expected, character.hex)
  assert.equal(character.output, "é")
})
