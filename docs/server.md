# The eCad server

`ecad-server` runs eCad's commands with no window. It reads and writes the
same files as the app: open a drawing, check it, route it, edit it, export
it. It's for scripts, for CI, and for AI agents such as Claude.

Each command is defined once, and the three ways in are thin wrappers over
the same code. A command does the same thing whichever way you call it.

## Build it

```
cargo build --release -p ecad-server
```

The binary is `target/release/ecad-server` under the Cargo target
directory. If `CARGO_TARGET_DIR` is set, look there instead. Run
`cargo metadata --format-version 1 --no-deps` and read `target_directory`
if you're not sure.

## The three ways in

| Way | Command | For |
|---|---|---|
| MCP | `ecad-server mcp` | An AI agent. JSON-RPC over stdin and stdout. One tool per command. |
| HTTP | `ecad-server http` | Scripts and other programs. `POST /v1/<command>` with JSON. |
| Call | `ecad-server call <command> [json]` | CI. One command in its own process, reply on stdout. |

### `mcp`

The client starts the server and talks to it over the pipe. Nothing
listens on the network. Routing jobs stop when the client closes the pipe.

### `http`

```
ecad-server http --root boards
curl -X POST -H 'Content-Type: application/json' \
  -d '{"path":"drawing-v1.json"}' http://127.0.0.1:7878/v1/open
```

`GET /openapi.json` gives the spec. It's the same one `docs/api/openapi.json`
holds.

Errors are always an `ApiError` body: a `code` and a `message`. The HTTP
status comes from the code:

| Status | Code | When |
|---|---|---|
| 200 | | Done. |
| 400 | `bad_argument` | The arguments don't make sense. |
| 401 | `unauthorized` | A token is needed and missing or wrong. |
| 403 | `outside_root` | A path outside the `--root` folders. |
| 403 | `unauthorized` | No token, and the `Host` isn't this machine. |
| 404 | `not_found` | No session, job, file, part or net by that name. An unknown command is also 404. |
| 405 | `bad_argument` | Not a POST. |
| 409 | `conflict` | The drawing has moved on, or the call would lose changes. |
| 413 | `bad_argument` | The body is over 1 MiB. |
| 415 | `bad_argument` | Not `Content-Type: application/json`. |
| 500 | `failed` | The work failed: a file won't read or write, a board won't import. |

### `call`

```
ecad-server call check '{"path": "board.ecad"}' --root boards
```

Exit codes:

| Code | Meaning |
|---|---|
| 0 | Done. The reply is on stdout. |
| 1 | The command failed. The `ApiError` is JSON on stderr. Or `check` found errors: the report is still on stdout, and a line on stderr says how many. Warnings alone are 0. |
| 2 | A mistake in how `call` was run: no command, an unknown command, JSON that doesn't parse, an extra argument, or a command that needs a session (below). |

`call` runs one command in a new process with no sessions, so it can't use
anything an earlier call made. Routing, undo and redo, and the edits need a session.
Use `mcp` or `http` for those. `call` refuses them with exit 2.

## Options

These work on `mcp`, `http` and `call`.

- `--root DIR` (repeatable). The folders the server may read and write.
  Default: the current folder. A path is relative to the first root. A path
  outside every root is refused with `outside_root`.
- `--library DIR`. The parts library. Give the folder that holds the parts
  (`Library/` in a checkout) when a drawing needs a part it doesn't hold.
- `--addr HOST:PORT` (`http` only). Default `127.0.0.1:7878`.
- `--token T` (`http` only). Every request then needs
  `Authorization: Bearer T`, `/openapi.json` too.

Safety:

- `http` listens on loopback (`127.0.0.1`) only, unless you give it a
  `--token`. Any other address without a token is refused at start.
- Without a token, a `Host` header that isn't `localhost` or a loopback
  address is refused. This stops a web page from reaching the server
  through DNS rebinding.
- POSTs must be `application/json`. The server sends no CORS headers, so a
  page you visit can't read a reply.
- Paths are checked against the roots. Nothing runs a shell or fetches a URL.

## Sessions

`open` and `import_kicad_board` make a session and return its `id`. Send the
id as `session` in later calls. `sessions` lists the open ones.

A session holds the drawing, its undo and redo steps, its path, whether it
has unsaved changes (`dirty`), and its `revision`.

- **`revision`** goes up with every change, and with undo and redo.
- **`base_revision`** can go on any edit, `save`, `save_as`, `route` and
  `lay`. If the drawing has moved on from that number, the call is refused
  with `conflict` and nothing changes. Read the drawing, then send the
  revision you read it at.
- **`undo`, `redo`, `history`.** `history` gives how many steps back and
  forward the session has.
- **`save`** writes the file. **`save_as`** writes a new one under a root.
  `text: true` writes the readable text form.
- **Nothing is saved over unseen.** `save` is refused with `conflict` when
  the file was changed outside the session: by the app, another session or
  version control. `open` it again to see it as it is, and make your edits
  there, or pass `overwrite: true` to replace it. If the app only saved
  where it was looking, that isn't a conflict. `save_as` is refused when
  there's already a file by that name, unless you pass `overwrite: true`.
- **With the app.** You can have a drawing open in both. When the server
  saves, the app shows a bar offering to reload it.
- **`close`** ends a session. With unsaved changes it's refused with
  `conflict`, unless you send `discard: true`, which loses them.

`import_kicad_board` opens a KiCad board (`.kicad_pcb`) as a session. It
brings in the rules from the `.kicad_pro` and `.kicad_dru` beside it. Its
footprints go into the drawing. The parts library isn't written.

Reading commands (`info`, `check`, `nets` and so on) take either a
`session` or a `path`. A `path` opens that eCad drawing for that one call
only. A `path` to a KiCad board doesn't work; import it first.

## Commands

All 45 commands, in groups. Names are exact: they're the MCP tool names,
the HTTP routes after `/v1/`, and the `call` names. MCP has one more tool,
`read_written` (see [Large replies over MCP](#large-replies-over-mcp)).

| Group | Command | What it does |
|---|---|---|
| Files | `open` | Open an eCad drawing as a session. |
| Files | `new` | Start an empty drawing as a session. |
| Files | `save` | Write the session's drawing to its file. |
| Files | `save_as` | Write it to a new file under a root. |
| Files | `close` | End a session. Refused with unsaved changes unless `discard`. |
| Files | `sessions` | The open sessions, with their dirty flag, revision and job. |
| Files | `import_kicad_board` | Open a KiCad board as a session. |
| Reading | `info` | The pages, parts, and the board: its outline and cut-outs, size, layers and copper counts. |
| Reading | `parts` | Each part, with its place on the board. |
| Reading | `nets` | The nets and how many pins each joins. |
| Reading | `net` | One net: its pins, class, limits and track width. |
| Reading | `connections` | The connections still to route, and how routable the board is. |
| Reading | `copper` | The tracks, vias, drafts and text, with ids. |
| Reading | `swaps` | The pin and gate swaps that leave the whole board better, with their keys. |
| Reading | `text_form` | The drawing in its readable text form. |
| Reading | `diff` | What changed against an older drawing file. |
| Checks | `check` | Design Check: every problem, with why and its fix. |
| Checks | `costs` | A rough cost and making time, with more or fewer layers. |
| Export | `export` | Manufacturing files, PDF, one SVG page, BOM, netlist or the bare board in STEP. |
| Routing | `route` | Start a routing job for the board's connections. |
| Routing | `improve` | Start a job that swaps pins and lays routes again to make the whole board better. |
| Routing | `job_status` | How far a routing job has got. |
| Routing | `job_wait` | Wait for a job to end, or for `timeout_s`. |
| Routing | `job_stop` | Stop a job and keep the ways found so far. |
| Routing | `job_resume` | Carry on a stopped job. |
| Routing | `candidates` | The ways a `route` job found, best first, with their figures. |
| Routing | `lay` | Lay one way, or an `improve` job's best board, as one undo step. |
| Edits | `move_part` | Move parts to a place or by a distance. |
| Edits | `rotate_part` | Turn parts by an angle, or to one. |
| Edits | `flip_part` | Put parts on the other side, or a given side. |
| Edits | `set_field` | Set a part's reference, value, footprint and so on. |
| Edits | `set_net_property` | Set a net's or a net class's properties. |
| Edits | `delete` | Delete tracks, vias, drafts, text and cut-outs by id. |
| Edits | `set_outline` | Give the board another outline, by its corners. |
| Edits | `add_cutout` | Cut a hole: a circle, a slot or any shape. |
| Edits | `set_cutout` | Change a cut-out's shape or name. |
| Edits | `import_outline` | Take the outline and cut-outs from a DXF. |
| Edits | `add_track` | Draw a track through points on one layer. |
| Edits | `remove_copper` | Remove some nets' copper, or trim dead copper. |
| Edits | `swap_pins` | Make a swap `swaps` suggests, by its key, and lay its routes too if asked. |
| Edits | `annotate` | Number the parts. |
| Edits | `apply_fix` | Apply a check's fix, by its `fix_key`. |
| History | `undo` | Undo the last change. |
| History | `redo` | Redo the change last undone. |
| History | `history` | How many steps back and forward. |

## Units

Lengths are millimetres. Places are board `[x, y]` in millimetres. Angles
are degrees, anticlockwise.

Locked parts: `move_part` and `rotate_part` refuse a locked part with
`conflict`. Unlock it in the app. `flip_part` doesn't check the lock.

## Routing, step by step

The values are what the server returned for `crossed.kicad_pcb`, one of
core's test boards.

1. `import_kicad_board` with `{"path": "crossed.kicad_pcb"}`. You get a
   `session` id and revision 1.
2. `route` with `{"session": "<id>"}`. It starts a job and answers at once
   with `job`, `state: "running"`, `done: 0` of `total: 36`.
3. `job_wait` with `{"job": "<job>", "timeout_s": 120}`. It returns when the
   job ends: `state: "done"`, `ways: 3`. If the time runs out first, the
   state is `running`. Call it again. Giving up the wait doesn't stop the job.
4. `candidates` with `{"job": "<job>"}`. You get the ways, best first. The
   best had `routed: 2`, `unrouted: 0`, `vias: 0`. Each way has a number,
   its `way`.
5. `lay` with `{"job": "<job>"}`. It lays the best way as one undo step:
   `laid: 2`, `missed: 0`, and the session's revision goes to 2.
6. `undo` with `{"session": "<id>"}`. Revision 3, `undo: 0`, `redo: 1`.

**Stop and resume.** `job_stop` keeps the ways found so far, and they can
be laid. `job_resume` carries on; a way stopped partway is tried again from
its start. `job_status` gives the status at once.

**Laying a way.** `lay` takes a `way` number from `candidates`; without one
it lays the best. Once the drawing has changed since the job began, `lay`
is refused with `conflict`: route again.

**Improving a board.** `improve` with `{"session": "<id>"}` starts a job
that routes what's open, then swaps pins and lays routes again, over and
over, keeping what makes the whole board better. Only copper the router
laid is taken up, and parts never move. Follow it with the same `job_`
commands. Once it has a better board, `improved` in the job's status gives
the board's figures `before` and `after`, and the `swaps` it made. When it
ends with nothing better but tracks that can be laid more neatly for
nothing, it gives that board, with `only_neater` true. With
`"neater": true` it ends by laying routes again to run and turn together, for
up to 1% more track and a few more bends. `lay`
puts that board on: its routes, and its swaps on the schematic. A job you
stopped early can be laid too, or carried on from its best board with
`job_resume`. It has no ways, so `candidates` refuses it, and so does `lay`
with a `way`. A large board takes many minutes: `steps` sets about how many
connections it routes in all, and it often ends sooner, when nothing helps.
`"effort": "thorough"` routes the board afresh every way first, does
the same from the best of those if it has more than 5 connections open, then
changes all of the boards and combines the best of them: it
usually routes more, for about five times the steps. Stopped, it carries on from where it was.

A session has one job at a time. An edit while a job runs is refused with
`conflict`.

## Editing, step by step

Every edit is one undo step, and an edit that changes nothing leaves the
revision where it was. The reply's `board` says what became of the routes:
`relaid` (laid again), `left` (not laid again, and why), and `opened` (nets
with more to route than before).

1. `open` with `{"path": "drawing-v3.json"}`. A session, revision 1.
2. `check` with `{"session": "<id>"}`. Each problem has a `fix_key` if it
   has a fix. Take the key from this reply.
3. `apply_fix` with `{"session": "<id>", "fix_key": "<fix_key>"}`. The reply
   has `changed: true` and revision 2. A key read before a change, or one
   whose fix has moved on, gives `conflict`.
4. `swap_pins` takes a `key` from `swaps`. On `crossed.kicad_pcb` (imported
   as a session) `swaps` lists two, each with a `gain` such as "1 fewer
   crossing, 0.3 mm shorter". A key sent again is refused with `conflict`,
   since the board no longer suggests that swap. Read `swaps` again.
   `swaps` tries each swap on a copy of the board, routing again what it
   opens, and leaves out those that make the board worse. `suggested` is how
   many there were to try, and `checked` how many it tried: it stops after
   about 20 seconds, and called again on the same session it carries on.
   `swap_pins` with `"lay": true` also lays the routes the swap was checked
   with, in the same undo step, giving the better board `swaps` found; the
   reply's `laid` says how many. It's refused with `conflict` if the board
   would be no better. Without `lay` it deletes the tracks that go with the
   swap and leaves what that opens to `route`.
5. `move_part` with `{"session": "<id>", "parts": [{"part": "U1A", "by": [2, 0]}]}`
   moves the part 2 mm in x. `"to": [15, 27]` puts its origin at that place
   instead.
6. A locked part such as `R2` is refused: "R2 is locked in place: unlock it
   in the app to move it".
7. `undo` and `redo` step the change back and forth. `history` tells how many.
8. `save` with `{"session": "<id>", "base_revision": 2}` writes the file.
   Sent with a revision that's out of date, it's refused with `conflict`.
   `close` on a session with unsaved changes is refused too, unless you
   send `discard: true`.

The other edits work the same way. Their arguments are in
[the spec](api/openapi.json), and in each MCP tool's own schema.

## The board's edge

`info` gives the board's `outline` and its `cutouts`, each a list of corners
in order. A corner is `[x, y]`, or `[x, y, bend]` where the side on to the
next is an arc. The bend is the tangent of a quarter of the arc's turn, more
than 0 for anticlockwise: 1 is a half circle, 0.4142 a quarter.

- **`set_outline`** takes `corners` the same way. To round them, give `round`,
  a radius:
  `{"session": "<id>", "corners": [[0, 0], [60, 0], [60, 40], [0, 40]], "round": 4}`.
- **`add_cutout`** takes a `shape`, and a `name` if you like. The reply's
  `cutout` is its id. A shape is one of:
  - `{"circle": {"at": [30, 20], "diameter": 8}}`
  - `{"slot": {"from": [10, 5], "to": [20, 5], "width": 3}}`, as a 3 mm cutter
    going from one point to the other makes it, so it's 13 mm long
  - `{"corners": {"corners": [[5, 5], [15, 5], [15, 12]], "round": 1}}`
- **`set_cutout`** takes the `id` and a new `shape`, `name`, or both. `delete`
  takes one away.
- **`import_outline`** takes the `path` of a text DXF under a root. Its largest
  loop is the outline and the loops inside it are cut-outs, in place of all
  the board had. If more than one `layer` could be it, or the file doesn't say
  its `units`, the call is refused, and the message says what there is to
  choose from and how big each would be.

An edge that crosses or touches itself is refused. Parts and copper stay where
they are: the reply's `notes` say what's now off the board. Run `check` for the
rest, such as a hole too narrow to mill or copper too near an edge.

## Exports

`export` takes a `kind`: `manufacturing`, `pdf`, `svg` (with `page`), `bom`,
`netlist`, `step` (the bare board) or `kicad_board` (a
`.kicad_pcb`, and a `.kicad_pro` with the board's rules). Give `to` to write the files under a root folder. Without
`to`, the files come back in the reply, each with `name`, `bytes` and
`text` or `base64`. `name` is what the files are named after, and can't have
a folder in it. A file that's there already is a `conflict`, and nothing is
written, unless you send `overwrite: true`.

`manufacturing` makes the Gerbers, drill files, positions and BOM CSVs, and
the fabrication notes. `files` picks some by name.

Over `mcp`, an export with no `to` that's more than 32 KiB (text or base64)
is written under `ecad-exports/` in the first root. The reply gives the
paths in `written`.

### Large replies over MCP

An agent can't take in a reply of hundreds of kilobytes, so over `mcp` any
reply of more than 32 KiB is written to a file under `ecad-exports/` in the
first root. What comes back is:

- the small fields, such as `revision`, `changed` or a report's `summary`
- `left_out`: what isn't there, and how big it is
- `written` and `bytes`: the file with the whole reply, and its size

An agent that can open files reads that one. For one that can't,
`read_written` takes the path as `written` and gives up to 24 KiB at a time.
Pass the `next` it gives as `from` to carry on, until `next` is null. It only
reads text files in `ecad-exports/`.

The same call writes the same file again. Nothing clears the folder: delete it
when you like, and keep it out of version control. `text_form` is the usual
one. For `copper`, name the `nets` you want. HTTP and `call` always send the
whole reply.

## Adding it to Claude Code

```
claude mcp add ecad -- /path/to/ecad-server mcp --root /path/to/boards
```

Give `--root` the folders the agent may read and write. Each `--root` adds
one. Leave it out and the folder you start Claude Code in is used.

## CI

This job fails the build when Design Check finds errors:

```
ecad-server call check '{"path": "board.ecad"}' --root boards > report.json
```

On the drawing `drawing-v3.json` (from core's tests), it prints the report
and exits 1, with `check found 2 error(s)` on stderr. On
`drawing-v1.json`, which has only warnings, it exits 0.

For a board that's a KiCad file, import it and check it over `mcp` or
`http`, since `call` can't open a KiCad board by path.
