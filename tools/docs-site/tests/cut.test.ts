import assert from "node:assert/strict"
import test from "node:test"
import { parse } from "smol-toml"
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

test("the test inspector describes the selected catalog cases and execution owners", () => {
  const suite = structuredClone(parse(read("buildins/cut/tests/cases.toml")))
  const { cases } = suite
  assert.ok(Array.isArray(cases))
  const byName = (name: string) => {
    const item = cases.find(entry => typeof entry === "object" && "name" in entry && entry.name === name)
    assert.ok(item && typeof item === "object" && "args" in item)
    return item
  }
  assert.equal(suite["reference"], "cut")
  assert.deepEqual(suite["checks"], ["help", "schema"])
  assert.equal(cases.length + 3, 45)
  const fixture = { fixture: "movies_tsv" }
  const bytes = byName("tsv_b8")
  assert.deepEqual(bytes.args, ["-b", "8", fixture])
  assert.ok(!("execution" in bytes))
  const native = byName("tsv_b1_8")
  assert.deepEqual(native.args, ["-b", "1-8", fixture])
  assert.equal("execution" in native && native.execution, "rust")
  const error = byName("rejects_positions_zero")
  assert.deepEqual(error.args, ["-c", "0"])
  assert.deepEqual("stdin" in error && error.stdin, { mode: "pipe", text: "abc" })
  assert.deepEqual("expect" in error && error.expect, {
    exit: 65, stdout: "", stderr_contains: "illegal list value: `0`",
  })
})
