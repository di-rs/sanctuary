import { describe, expect, it } from "vite-plus/test";
import { argument, catalog, command } from "../../testing/catalog";
import { compareCommand } from "./catalog-diff";

describe("public interface comparison", () => {
  it("distinguishes added, removed and help-only changes", () => {
    const cli = catalog("a".repeat(40)).clis[0];
    const tree = compareCommand(cli.head.command, cli.base?.command ?? null, cli.comparison);
    expect(tree.args.map((row) => [row.argument.id, row.change])).toEqual([
      ["help", "unchanged"],
      ["number", "changed"],
      ["format", "added"],
      ["old", "removed"],
    ]);
  });
  it("matches stable IDs and unique public spellings but never guesses a rename", () => {
    const base = command({ args: [argument({ id: "old-id", aliases: ["--assist"] })] });
    const internal = command({ args: [argument({ id: "new-id", aliases: ["--assist"] })] });
    expect(compareCommand(internal, base, "available").args[0].change).toBe("unchanged");
    const renamed = command({ args: [argument({ id: "old-id", long: "assist", short: null })] });
    expect(compareCommand(renamed, base, "available").args[0].change).toBe("changed");
    const unknown = command({ args: [argument({ id: "another", long: "another", short: null })] });
    expect(compareCommand(unknown, base, "available").args.map((a) => a.change)).toEqual([
      "added",
      "removed",
    ]);
  });
  it("compares nested commands within their path and follows public command aliases", () => {
    const base = command({
      subcommands: [command({ name: "run", args: [] }), command({ name: "old", args: [] })],
    });
    const head = command({
      subcommands: [
        command({ name: "execute", aliases: ["run"], args: [] }),
        command({ name: "new", args: [] }),
      ],
    });
    const tree = compareCommand(head, base, "available");
    expect(tree.children.map((c) => [c.path, c.change])).toEqual([
      [["execute"], "changed"],
      [["new"], "added"],
      [["old"], "removed"],
    ]);
  });
  it("leaves shared spellings unpaired when either side has multiple candidates", () => {
    const flag = (id: string) => argument({ id, aliases: ["--shared"], short: null, long: null });
    const child = (name: string) => command({ name, aliases: ["shared"], args: [] });
    const base = command({
      args: [flag("old")],
      subcommands: [child("first-old"), child("second-old")],
    });
    const head = command({
      args: [flag("first-new"), flag("second-new")],
      subcommands: [child("new")],
    });
    const tree = compareCommand(head, base, "available");
    expect(tree.args.map(({ argument, change }) => [argument.id, change])).toEqual([
      ["first-new", "added"],
      ["second-new", "added"],
      ["old", "removed"],
    ]);
    expect(tree.children.map(({ command, change }) => [command.name, change])).toEqual([
      ["new", "added"],
      ["first-old", "removed"],
      ["second-old", "removed"],
    ]);
  });
  it("ignores ordering, whitespace and generated usage layout", () => {
    const base = command({
      args: [
        argument({ aliases: ["--a", "--b"], possible_values: ["x", "y"] }),
        argument({ id: "other", long: "other" }),
      ],
    });
    const head = structuredClone(base);
    head.args.reverse();
    head.args[1].aliases.reverse();
    head.args[1].possible_values.reverse();
    head.args[1].help = " Print\n help ";
    head.usage = "different layout";
    const tree = compareCommand(head, base, "available");
    expect(tree.change).toBe("unchanged");
    expect(tree.args.map((row) => row.change)).toEqual(["unchanged", "unchanged"]);
  });
  it.each([
    { long_help: "More detail" },
    { default_values: ["text"] },
    { required: true },
    { num_args: { min: 1, max: 1 } },
    { num_args: { min: 0, max: null } },
    { possible_values: ["text"] },
  ])("detects a single argument change %j", (change) => {
    const original = argument({ num_args: { min: 0, max: 1 } });
    const base = command({ args: [original] });
    const tree = compareCommand(command({ args: [{ ...original, ...change }] }), base, "available");
    expect(tree.args[0].change).toBe("changed");
  });
  it.each([{ long_about: "Detailed usage" }, { usage_override: "catr FILE" }])(
    "detects a single command change %j",
    (change) => {
      expect(compareCommand(command(change), command(), "available").change).toBe("changed");
    },
  );
  it("marks inherited global changes in child commands", () => {
    const arg = argument({ global: true });
    const base = command({ args: [arg], subcommands: [command({ name: "child", args: [arg] })] });
    const head = structuredClone(base);
    head.args[0].help = "Changed global";
    head.subcommands[0].args[0].help = "Changed global";
    const tree = compareCommand(head, base, "available");
    expect(tree.args[0].change).toBe("changed");
    expect(tree.children[0].args[0].change).toBe("changed");
  });
  it("keeps unavailable baselines unmarked and marks entirely new CLIs", () => {
    expect(compareCommand(command(), null, "unavailable").change).toBe("unchanged");
    const tree = compareCommand(command(), null, "added");
    expect(tree.change).toBe("added");
    expect(tree.args[0].change).toBe("added");
  });
});
