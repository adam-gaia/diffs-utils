# Implementation Plan: Tree Diff (Path B — Recursive)

## Overview

Implement `Tree::diff` with a proper recursive design that can express
"same name, but children differ" for inner nodes at any depth.

______________________________________________________________________

## Step 1 — Fix bug in `diff_a_has_extra_file_produces_delete`

The test currently sets `a = make_tree(&["a.txt"])` but expects `[Same, Delete]`,
which requires two elements in `a`. Change it to:

```rust
let a = make_tree(&["a.txt", "b.txt"]);
```

______________________________________________________________________

## Step 2 — Redesign `Change` to carry recursive diffs

The flat `Change::Same` cannot express "same name, but inner children differ".
Replace the current `Change` enum with:

```rust
pub enum Change {
    Delete,
    Insert,
    Same,
    Modified(TreeDiff),  // same name, but inner node children differ
}
```

`Modified` is only ever produced for matched `Inner` nodes whose recursive diff
is not `TreeDiff::Same`. Matched `Leaf` nodes (same name) always produce `Same`.

Update the six existing test assertions to use the new variants. Since all
existing tests use only flat `Leaf` children, they only use `Same`, `Delete`,
and `Insert` — no test changes are needed beyond ensuring the enum still
compiles with those names.

______________________________________________________________________

## Step 3 — Add trait bounds to `Tree::diff`

The algorithm must compare child values (`Ord`) and detect inner vs leaf nodes
at matched positions (no extra bound needed — the `NodeRef` variant handles this).

Add a `where` clause to the default method:

```rust
fn diff(&self, other: &Self) -> Result<TreeDiff>
where
    <Self::Inner as TreeNode>::Value: Ord,
    <Self::Leaf as TreeNode>::Value: Ord + PartialEq<<Self::Inner as TreeNode>::Value>,
    Self::Inner: Clone,
    Self::Leaf: Clone,
```

`Dir` and `File` both use `String` as their value type, so `FileTree` satisfies
all of these without any changes.

______________________________________________________________________

## Step 4 — Implement `fn lcs`

A private free function:

```rust
fn lcs<T: PartialEq>(a: &[T], b: &[T]) -> Vec<Vec<usize>>
```

Standard O(m×n) DP table. `table[i][j]` = length of the longest common
subsequence of `a[0..i]` and `b[0..j]`.

______________________________________________________________________

## Step 5 — Implement `fn edit_script` (backtrack the LCS table)

A private free function that backtracks from `(m, n)` to `(0, 0)` and produces
a `Vec<EditOp>` (a local enum used internally before resolving recursion):

```
if a[i-1] == b[j-1]: emit Matched(i-1, j-1), go to (i-1, j-1)
elif table[i-1][j] >= table[i][j-1]: emit Delete, go to (i-1, j)
else: emit Insert, go to (i, j-1)
```

Reverse the result. `Matched` carries the indices into `a` and `b` so the
caller can inspect whether both sides are `Inner` nodes and recurse.

______________________________________________________________________

## Step 6 — Implement `fn diff_node_sequences`

A private generic function that orchestrates the full diff for one level:

```rust
fn diff_node_sequences<I, L>(
    mut a: Vec<NodeRef<I, L>>,
    mut b: Vec<NodeRef<I, L>>,
) -> Vec<Change>
where
    I: InnerNode<Child = NodeRef<I, L>> + Clone,
    L: LeafNode + Clone,
    I::Value: Ord,
    L::Value: Ord + PartialEq<I::Value>,
```

Steps inside:

1. Sort `a` and `b` by node value (ascending). This normalises filesystem
   readdir order, which is non-deterministic.
1. Extract a `Vec` of keys from each side for the LCS comparison.
1. Call `lcs` on the key sequences.
1. Call `edit_script` to get the raw ops.
1. Walk the ops and convert to `Vec<Change>`:
   - `Delete` → `Change::Delete`
   - `Insert` → `Change::Insert`
   - `Matched(i, j)` → inspect `a[i]` and `b[j]`:
     - Both `Inner` → recurse: call `diff_node_sequences` on their children.
       If the recursive result is all-same → `Change::Same`, else
       `Change::Modified(TreeDiff::Diff(recursive_changes))`.
     - Otherwise (at least one `Leaf`) → `Change::Same` (values already matched
       by LCS, leaf nodes have no children to recurse into).

______________________________________________________________________

## Step 7 — Implement `Tree::diff` default method

```rust
fn diff(&self, other: &Self) -> Result<TreeDiff>
where ...
{
    let a_root = self.root();
    let b_root = other.root();

    let a_children = children_of(a_root);   // helper: Inner -> children, Leaf -> vec![]
    let b_children = children_of(b_root);

    let changes = diff_node_sequences(a_children, b_children);

    if changes.is_empty() || changes.iter().all(|c| matches!(c, Change::Same)) {
        Ok(TreeDiff::Same)
    } else {
        Ok(TreeDiff::Diff(changes))
    }
}
```

Add a small private helper `fn children_of<I, L>(node: NodeRef<I, L>) -> Vec<NodeRef<I, L>>`
that pattern-matches and calls `.children().into_iter().collect()` for `Inner`,
returning an empty `Vec` for `Leaf`.

Edge case: if both roots are `Leaf` nodes, compare their values directly —
equal → `TreeDiff::Same`, different → `TreeDiff::Diff(vec![Change::Delete, Change::Insert])`.

______________________________________________________________________

## Step 8 — Run `cargo test`

All 6 existing tests should pass. Fix any compilation or logic errors before
proceeding.

______________________________________________________________________

## Step 9 — Add deeper tests

Add tests to cover the recursive cases now that the type system supports them:

- Two identical two-level trees (dir containing files) → `TreeDiff::Same`
- Dir name matches in both trees but contains different files
  → `TreeDiff::Diff([Modified(TreeDiff::Diff([Delete, Insert]))])`
- One side has a dir, other side has a file with the same name
  → treated as `Delete` + `Insert` (type mismatch means no LCS match)
- Mixed children (files and subdirs at the same level) with partial overlap

______________________________________________________________________

## Key decisions already made

| Question | Decision |
|---|---|
| Path A (flat) vs Path B (recursive) | **Path B** |
| Redesign `Change` now or defer | **Now** — `Modified(TreeDiff)` variant added |
| Sort children inside diff or require sorted input | **Sort inside** `diff_node_sequences` |
| Require `I::Value == L::Value` | **Yes** — bound `L::Value: PartialEq<I::Value>` |
| External LCS crate vs hand-rolled | **Hand-rolled** — no new dependencies |
