import type { Argument, Catalog, CliCatalog, Command } from "../services/catalog";
import { flagNames } from "./shell";

export type Change = "added" | "changed" | "removed" | "unchanged";
export interface ArgumentView {
  argument: Argument;
  change: Change;
}
export interface CommandView {
  command: Command;
  path: string[];
  change: Change;
  args: ArgumentView[];
  children: CommandView[];
}

export function indexCatalog(
  catalog: Catalog | null | undefined,
): ReadonlyMap<string, CommandView> {
  const commands = new Map<string, CommandView>();
  for (const { name, head, base, comparison } of catalog?.clis ?? []) {
    commands.set(name, compareCommand(head.command, base?.command ?? null, comparison));
  }
  return commands;
}

const prose = (value: string) => value.replace(/\s+/g, " ").trim();
function argumentSignature(arg: Argument): string {
  return JSON.stringify([
    arg.short,
    arg.long,
    [...arg.aliases].sort(),
    prose(arg.help),
    prose(arg.long_help ?? ""),
    arg.value_names,
    arg.default_values,
    [...arg.possible_values].sort(),
    arg.required,
    arg.index,
    arg.num_args.min,
    arg.num_args.max,
    arg.action,
    arg.global,
    arg.owner,
  ]);
}

function commandSignature(cmd: Command): string {
  return JSON.stringify([
    cmd.name,
    prose(cmd.about),
    prose(cmd.long_about ?? ""),
    [...cmd.aliases].sort(),
    prose(cmd.usage_override ?? ""),
  ]);
}

function compareSignatures(before: string, after: string): Change {
  return before === after ? "unchanged" : "changed";
}

const spellings = (arg: Argument) => [
  ...arg.aliases,
  ...Object.values(flagNames(arg)).filter(Boolean),
];

function matchEntries<T extends object>(
  head: T[],
  base: T[],
  identity: (entry: T) => string,
  publicNames: (entry: T) => string[],
) {
  const remaining = new Set(base);
  const byIdentity = new Map(base.map((entry) => [identity(entry), entry] as const));
  const matches = new Map<T, T>();

  // Reserve exact matches before looking for unique shared spellings on both sides.
  for (const entry of head) {
    const previous = byIdentity.get(identity(entry));
    if (previous) {
      matches.set(entry, previous);
      remaining.delete(previous);
    }
  }
  const sharesName = (entry: T, previous: T) => {
    const names = publicNames(previous);
    return publicNames(entry).some((name) => names.includes(name));
  };
  const unmatched = head.filter((entry) => !matches.has(entry));
  for (const entry of unmatched) {
    const candidates = [...remaining].filter((old) => sharesName(entry, old));
    if (candidates.length !== 1) continue;
    const [previous] = candidates;
    const contenders = unmatched.filter(
      (other) => !matches.has(other) && sharesName(other, previous),
    );
    if (contenders.length === 1) {
      matches.set(entry, previous);
      remaining.delete(previous);
    }
  }
  return { matches, remaining };
}

function compareArgs(
  head: Argument[],
  base: Argument[],
  mode: CliCatalog["comparison"] | "removed",
): ArgumentView[] {
  if (mode !== "available")
    return head.map((argument) => ({
      argument,
      change: mode === "unavailable" ? "unchanged" : mode,
    }));
  const { matches, remaining } = matchEntries(head, base, (arg) => arg.id, spellings);
  return [
    ...head.map((argument): ArgumentView => {
      const old = matches.get(argument);
      return {
        argument,
        change: old
          ? compareSignatures(argumentSignature(old), argumentSignature(argument))
          : "added",
      };
    }),
    ...[...remaining].map((argument): ArgumentView => ({
      argument,
      change: "removed",
    })),
  ];
}

export function compareCommand(
  command: Command,
  base: Command | null,
  mode: CliCatalog["comparison"] | "removed",
  path: string[] = [],
): CommandView {
  const args = compareArgs(command.args, base?.args ?? [], mode);
  const { matches, remaining } = matchEntries(
    command.subcommands,
    base?.subcommands ?? [],
    (child) => child.name,
    (child) => [child.name, ...child.aliases],
  );
  const children = command.subcommands.map((child) => {
    const previous = matches.get(child);
    return compareCommand(
      child,
      previous ?? null,
      mode === "available" && !previous ? "added" : mode,
      [...path, child.name],
    );
  });
  if (mode === "available")
    for (const old of remaining) {
      children.push(compareCommand(old, null, "removed", [...path, old.name]));
    }
  const change =
    mode === "added" || mode === "removed"
      ? mode
      : base
        ? compareSignatures(commandSignature(base), commandSignature(command))
        : "unchanged";
  return { command, path, change, args, children };
}
