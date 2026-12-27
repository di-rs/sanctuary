# Keep files in a saved box

A box is a workspace that outlives the runs using it. Each run, a script or a
terminal, gets a fresh sandbox with the box's files at `/workspace`. The files
survive a finished run, a crash and a reboot of the host. Running programs do not:
only files carry over.

- [Use a box](#use-a-box)
- [Try a script without keeping its changes](#try-a-script-without-keeping-its-changes)
- [What a run sees](#what-a-run-sees)
- [Limits and deletion](#limits-and-deletion)
- [Copies away from the host](#copies-away-from-the-host)
- [How the files are stored](#how-the-files-are-stored)

## Use a box

With a [local Boxie](run-a-script.md#start-boxie) running, create a box and pass its
ID to each run:

```sh
uv run --locked sdev boxie box create --megabytes 256
uv run --locked sdev boxie run build.sh --box BOX_ID
uv run --locked sdev boxie run test.sh --box BOX_ID
uv run --locked sdev boxie box list
uv run --locked sdev boxie box delete BOX_ID
```

`box create --key NAME` returns the same box each time, so a retry never creates a
second one. Through the [API](consumer-api.md#manage-artifacts-and-sandboxes), add
`box_id` to a job or sandbox request.

One run uses a box at a time. A second one is refused with HTTP 409 until Boxie has
confirmed that the first run's container is gone, shortly after its result is ready.
The command retries for five seconds, so one run can directly follow another.

## Try a script without keeping its changes

A dry run executes a script on a throwaway copy of the box, then lists the files it
added, modified and deleted:

```sh
uv run --locked sdev boxie run clean-up.sh --box BOX_ID --dry-run
```

```text
boxie: dry run, the box is unchanged; the script would change:
  deleted  cache/
  modified settings.json
```

The script really runs, with the same files, free space and limits as in the box.
Its output, exit code and `$BOXIE_OUTPUT` files are returned as usual. The box itself
stays as it was, and the copy is deleted.

- Names ending in `/` are directories, and `./` is the workspace itself. A deleted directory is listed once, without
  its contents.
- A file counts as modified when its contents, type or permissions changed. A new
  timestamp alone does not count.
- The list shares the job's output limit and holds at most 10,000 changes. The
  command says when the list is incomplete, for example because the script made a
  directory unreadable or nested directories more than 32 deep.
- A dry run holds the box like any other run, and its copy counts toward the storage
  budget until it is deleted, usually within a minute of the run's end.
- Terminals have no dry run.

Only the box is protected. Boxie's sandboxes have no network, so a script cannot
change anything elsewhere. A dry run could not undo such a change.

Through the API, add `"dry_run": true` next to `box_id` in a job request.

## What a run sees

- A new box is empty. The example files of an ordinary terminal are not added.
- Programs saved in the box can be executed, unlike in a temporary workspace.
- `/tmp` and every other path start clean on each run.
- A job's `$BOXIE_OUTPUT` is `/output`. It starts empty, so a result never includes
  files from an earlier run.
- Terminals read no startup files or command history from the box, so nothing saved
  in it can prevent a terminal from opening. Command history lasts for one terminal.

If a run ends partway, for example because the host lost power, the box keeps what
had been written by then. Boxie does not undo a partial run.

## Limits and deletion

A box reserves its full size on the host's disk, so a full server cannot break a box
that already exists. A run that fills its box gets "No space left on device"; free
space in the next run or terminal. The size cannot be changed later. The operator sets the
[storage budgets](configuration.md#saved-box-storage), and a box over budget is
refused with HTTP 507.

Deleting a box removes its files for good, usually within a minute. A box that no run
has used for 30 days is deleted the same way. The operator can
[change that period](configuration.md#saved-box-lifetime).

Runs share the disk's speed with everything else on the host. Boxie limits how much
a box can store, not how fast a run reads or writes it.

Without [copies away from the host](#copies-away-from-the-host), losing the host's disk
loses every box.

## Copies away from the host

An operator can [turn on box backups](configuration.md#back-up-saved-boxes). Boxie then
copies each box to other storage, usually within a minute of the end of a run. `box list`
says `backed-up` when the copy includes the last run, and `not-backed-up` otherwise.

- Only a box that no run is using is copied, so a long terminal session is copied after it
  ends. A run that starts during a copy goes ahead, and the copy is made again later.
- After a lost disk, the operator brings the boxes back with the same IDs, owners and
  keys. Anything written after the last copy is gone. The API then returns
  `restored_from`, the time of that box's last use before its copy.
- Copies are for lost disks. There is no command to return a box to an earlier state.
- Deleting a box deletes its copies too, usually within a minute and at the latest
  within about a day. The storage frees the space in a daily clean-up.

Through the API, a box is safe when `backed_up_at` is not older than `last_used_at`.

## How the files are stored

Each box is an ext4 disk image in the supervisor's data directory. For a run, the
supervisor attaches the image to a loop device whose number belongs to that box
alone, and Docker mounts it as the sandbox's `/workspace`. The image detaches when the
sandbox ends. If the supervisor dies before the sandbox starts, the image detaches
too, and a container started late fails instead of opening another box.

The first run creates the image. If the image of a used box is missing, the run fails
rather than starting with an empty workspace.

Between runs the supervisor removes the box's loop device from the host. If another
program still takes the device in the meantime, runs in that box fail until it lets go.
Use one Boxie installation per host, because installations do not coordinate their
device numbers.

A dry run gets a second image, copied from the first, on a loop device of its own. The
original is mounted read-only beside it, so the program that captures the job's output
can compare the two once the script's processes are gone. The supervisor
deletes the copy after the run, or after its own restart.

The host needs the `loop` kernel module, which common Linux distributions include.
Without it, runs in a box fail and everything else works.

[Boxie documentation](../README.md#documentation)
