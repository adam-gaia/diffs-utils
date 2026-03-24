# file_tree

WIP status

This crate defines a set of traits for trees and implements them for a
filesystem tree.

## Traits (`src/lib.rs`)

- `Tree` — a tree with a root node. Provides a `diff` default method.
- `TreeNode` — any node; has an associated `Value` type and a `value()` getter.
- `InnerNode: TreeNode` — a node with children (e.g. a directory).
- `LeafNode: TreeNode` — a terminal node (e.g. a file).
- `NodeRef<I, L>` — enum wrapping either an inner or leaf node.

## Diff system

`Tree::diff` compares two trees and returns a `TreeDiff`:

- `TreeDiff::Same` — trees are identical.
- `TreeDiff::Diff(Vec<Change>)` — edit script over the root's children.

`Change` variants:

- `Same` — node exists in both trees with identical subtree.
- `Insert` — node present only in the other tree.
- `Delete` — node present only in this tree.
- `Modified(TreeDiff)` — node name matches in both trees but inner children differ.

The algorithm sorts children by value before diffing (normalises filesystem
readdir order), then runs an LCS-based diff. Children are matched by variant
and value — an `Inner` node never matches a `Leaf` even if names are equal.

`Tree::diff` requires `Value: Ord + Borrow<InnerValue>` on the leaf type, and
`Value: Ord` on the inner type. Both are satisfied by `String`.

## Filesystem implementation

- `FileTree` — implements `Tree`; built from a directory path via `FileTree::from_dir`.
- `Dir` — implements `InnerNode`; value is the directory name.
- `File` — implements `LeafNode`; value is the file name.

## Printing system

Not yet implemented.

## TODOs

- Split into two crates: trait definitions vs. filesystem implementation.
- Implement the pretty-print system.
- Handle the root-is-`Leaf` edge case in `Tree::diff`.
