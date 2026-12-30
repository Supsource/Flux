# Commit graph

Flux draws the ancestry supplied by a single topological walk. Refs label commits and do not define ancestry. Children appear before parents even with clock skew. Git decides the order of independent lines of development. Never sort received pages by date.

## Incremental layout

`flux_git::history::graph::Layout` keeps an indexed frontier. Each occupied slot identifies one awaited parent and its color sequence number. For each row the layout consumes its waiting slot or starts a tip in the lowest free slot. An incoming segment is drawn only for a waiting commit. Other active lanes continue vertically. The first parent inherits the released lane and color unless it already has a waiting lane. Later parents reuse existing destinations or claim free slots in parent order. Edges join at the bottom of the row. A root emits no outgoing segment. Independent roots have no connecting segment. An octopus merge emits one edge per traversed parent.

A Node stores the lane, color, incoming flag, visible continuing lanes, ordered destinations and a clipping flag. The cursor keeps the frontier between calls even when old rows leave the desktop window. First-parent mode extends only the first edge. Filtering switches to a list. A shallow boundary can end a visible lane early. Displayed child links derive from loaded parent IDs.

## Native rendering

The GPUI uniform list creates visible rows. A canvas uses theme ROW, MD and SM for vertical extent, lane pitch and inset. Paths use the six Git graph colors modulo the lane sequence. Hollow markers distinguish merges. Colors repeat and carry no branch identity. Up to ten lanes are painted. An ellipsis warns of hidden lanes. Never draw a substitute edge across clipped or omitted history.

Layout scans the current lane array per parent and row. Work grows with concurrent lanes. The guard at 4,096 slots stops excessive fan-out. Each visible row also caps parent count at 128. The graph is a selectable list with commit actions, without a separate zoomable or horizontally pannable graph surface.

![Incremental page in detached history](screenshots/history-large.png)

Use `cargo test -p flux-git --test history`, `cargo test -p flux-git octopus` and the [history benchmark](benchmarks.md#phase-9). Check page-by-page output against a single pass and inspect both themes at the first page boundary.

## [Advanced local operations](advanced-operations.md)

Replay selections store immutable IDs in click order. Lanes and decoration order do not determine operation order. Recovery anchors are available through an explicit tip walk.

## Interactive rebase

The planner uses original and proposed positions and immutable mappings. Synthetic preview commits are excluded from the live graph until publication. See [planner](interactive-rebase.md) and [session safety](rebase-sessions.md).

## Historical investigation

Opening the [bisect](bisect.md) target focuses its immutable ID. The badge is a navigation cue. The engine ranks reachable commits independently of graph layout or visible pages.

## [Local stacks](stacked-branches.md)

The dependency chain lives in a separate overlay. Graph lanes and parent edges still follow commit objects even when a declared parent has moved.
