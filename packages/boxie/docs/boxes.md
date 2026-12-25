# Keep files in a saved box

A box is a workspace that outlives the runs using it. Each run, a script or a
terminal, gets a fresh sandbox with the box's files at `/workspace`. The files
survive a finished run, a crash and a reboot of the host. Running programs do not:
only files carry over.

- [Use a box](#use-a-box)
- [What a run sees](#what-a-run-sees)
- [Limits and deletion](#limits-and-deletion)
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

Boxes exist only on their host. They are not backed up, and losing the host's disk
loses them.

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

The host needs the `loop` kernel module, which common Linux distributions include.
Without it, runs in a box fail and everything else works.

[Boxie documentation](../README.md#documentation)
