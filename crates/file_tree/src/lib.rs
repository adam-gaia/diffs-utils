use anyhow::Result;
use std::{
    borrow::Borrow,
    fmt::Display,
    fs,
    path::{Path, PathBuf},
};

pub trait Tree {
    type Inner: InnerNode<Child = NodeRef<Self::Inner, Self::Leaf>>;
    type Leaf: LeafNode;

    fn root(&self) -> NodeRef<Self::Inner, Self::Leaf>;

    fn diff(&self, other: &Self) -> Result<TreeChanges>
    where
        <Self::Inner as TreeNode>::Value: Ord,
        <Self::Leaf as TreeNode>::Value: Ord + Borrow<<Self::Inner as TreeNode>::Value>,
    {
        let a_children = children_of(self.root());
        let b_children = children_of(other.root());
        let changes = diff_node_sequences(a_children, b_children);
        if changes.is_empty() || changes.iter().all(|c| matches!(c, Change::Same)) {
            Ok(TreeChanges::Same)
        } else {
            Ok(TreeChanges::Diff(changes))
        }
    }
}

pub trait TreeNode {
    type Value;
    fn value(&self) -> &Self::Value;
}

pub trait InnerNode: TreeNode {
    type Child;
    type Children: IntoIterator<Item = Self::Child>;
    fn children(&self) -> Self::Children;
}

pub trait LeafNode: TreeNode {}

#[derive(Debug, Clone)]
pub enum NodeRef<I, L> {
    Inner(I),
    Leaf(L),
}

fn file_name(path: &Path) -> String {
    path.file_name().unwrap().to_str().unwrap().to_string()
}

#[derive(Debug, Eq, PartialEq)]
pub enum Change {
    Delete,
    Insert,
    Same,
    /// Both trees have a node with this name, but the node's children differ.
    /// Only produced for matched `Inner` nodes.
    Modified(TreeChanges),
}

#[derive(Debug, PartialEq, Eq)]
pub enum TreeChanges {
    Same,
    Diff(Vec<Change>),
}

impl Display for TreeChanges {
    fn fmt(&self, _f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        todo!()
    }
}

// --- diff helpers ---

fn node_key<I, L>(node: &NodeRef<I, L>) -> &I::Value
where
    I: TreeNode,
    L: TreeNode,
    L::Value: Borrow<I::Value>,
{
    match node {
        NodeRef::Inner(i) => i.value(),
        NodeRef::Leaf(l) => l.value().borrow(),
    }
}

fn nodes_match<I, L>(a: &NodeRef<I, L>, b: &NodeRef<I, L>) -> bool
where
    I: TreeNode,
    I::Value: PartialEq,
    L: TreeNode,
    L::Value: Borrow<I::Value>,
{
    match (a, b) {
        (NodeRef::Inner(ai), NodeRef::Inner(bi)) => ai.value() == bi.value(),
        (NodeRef::Leaf(al), NodeRef::Leaf(bl)) => al.value().borrow() == bl.value().borrow(),
        _ => false,
    }
}

/// Builds an LCS DP table. `table[i][j]` = LCS length of `a[0..i]` and `b[0..j]`.
fn lcs<T, F>(a: &[T], b: &[T], eq: F) -> Vec<Vec<usize>>
where
    F: Fn(&T, &T) -> bool,
{
    let m = a.len();
    let n = b.len();
    let mut table = vec![vec![0usize; n + 1]; m + 1];
    for i in 1..=m {
        for j in 1..=n {
            table[i][j] = if eq(&a[i - 1], &b[j - 1]) {
                table[i - 1][j - 1] + 1
            } else {
                table[i - 1][j].max(table[i][j - 1])
            };
        }
    }
    table
}

fn children_of<I, L>(node: NodeRef<I, L>) -> Vec<NodeRef<I, L>>
where
    I: InnerNode<Child = NodeRef<I, L>>,
{
    match node {
        NodeRef::Inner(inner) => inner.children().into_iter().collect(),
        NodeRef::Leaf(_) => vec![],
    }
}

/// Diffs two ordered sequences of nodes, recursing into matched `Inner` pairs.
fn diff_node_sequences<I, L>(mut a: Vec<NodeRef<I, L>>, mut b: Vec<NodeRef<I, L>>) -> Vec<Change>
where
    I: InnerNode<Child = NodeRef<I, L>>,
    L: LeafNode,
    I::Value: Ord,
    L::Value: Ord + Borrow<I::Value>,
{
    a.sort_by(|x, y| node_key::<I, L>(x).cmp(node_key::<I, L>(y)));
    b.sort_by(|x, y| node_key::<I, L>(x).cmp(node_key::<I, L>(y)));

    let table = lcs(&a, &b, |x, y| nodes_match(x, y));

    let mut changes = Vec::new();
    let mut i = a.len();
    let mut j = b.len();

    while i > 0 || j > 0 {
        if i > 0 && j > 0 && nodes_match(&a[i - 1], &b[j - 1]) {
            let change = match (&a[i - 1], &b[j - 1]) {
                (NodeRef::Inner(ai), NodeRef::Inner(bi)) => {
                    let a_ch: Vec<_> = ai.children().into_iter().collect();
                    let b_ch: Vec<_> = bi.children().into_iter().collect();
                    let child_changes = diff_node_sequences(a_ch, b_ch);
                    if child_changes.is_empty()
                        || child_changes.iter().all(|c| matches!(c, Change::Same))
                    {
                        Change::Same
                    } else {
                        Change::Modified(TreeChanges::Diff(child_changes))
                    }
                }
                _ => Change::Same,
            };
            changes.push(change);
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || table[i][j - 1] >= table[i - 1][j]) {
            changes.push(Change::Insert);
            j -= 1;
        } else {
            changes.push(Change::Delete);
            i -= 1;
        }
    }

    changes.reverse();
    changes
}

// TODO: turn above into lib crate
///////////////////////////////////////////////
// TODO: turn below into other crate that depends on above lib stuff

#[derive(Debug, Clone)]
pub enum FileKind {
    Regular,
    Symlink { target: PathBuf },
    Unknown,
}

#[derive(Clone, Debug)]
pub struct File {
    name: String,
    kind: FileKind,
}

pub type Child = NodeRef<Dir, File>;

impl Child {
    pub fn from_entry(path: &Path, entry: fs::DirEntry) -> Result<Self> {
        let metadata = entry.metadata()?;

        let child = if metadata.is_dir() {
            NodeRef::Inner(Dir::from_path(path)?)
        } else {
            let kind = if metadata.is_symlink() {
                let target = fs::read_link(path)?;
                FileKind::Symlink { target }
            } else if metadata.is_file() {
                FileKind::Regular
            } else {
                FileKind::Unknown
            };
            let name = file_name(path);
            NodeRef::Leaf(File { name, kind })
        };

        Ok(child)
    }
}

pub type Children = Vec<Child>;

pub fn children_from_dir(path: &Path) -> Result<Children> {
    let mut children = Vec::new();
    for entry in fs::read_dir(&path)? {
        let entry = entry?;
        let path = entry.path();
        let child = Child::from_entry(&path, entry)?;
        children.push(child);
    }
    Ok(children)
}

#[derive(Debug, Clone)]
pub struct Dir {
    name: String,
    children: Children,
}

impl Dir {
    pub fn from_path(path: &Path) -> Result<Self> {
        let name = file_name(path);
        let children = children_from_dir(path)?;
        Ok(Self { name, children })
    }
}

impl TreeNode for Dir {
    type Value = String;

    fn value(&self) -> &Self::Value {
        &self.name
    }
}

impl InnerNode for Dir {
    type Child = NodeRef<Dir, File>;
    type Children = std::vec::IntoIter<Self::Child>;

    fn children(&self) -> Self::Children {
        self.children.clone().into_iter()
    }
}

impl TreeNode for File {
    type Value = String;

    fn value(&self) -> &Self::Value {
        &self.name
    }
}

impl LeafNode for File {}

#[derive(Debug, Clone)]
pub struct FileTree {
    /// Path to root
    path: PathBuf,
    root: Dir,
}

impl FileTree {
    pub fn from_dir(path: PathBuf) -> Result<Self> {
        let root = Dir::from_path(&path)?;
        Ok(Self { path, root })
    }
}

impl Tree for FileTree {
    type Inner = Dir;
    type Leaf = File;

    fn root(&self) -> NodeRef<Self::Inner, Self::Leaf> {
        NodeRef::Inner(self.root.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_file(name: &str) -> Child {
        NodeRef::Leaf(File {
            name: name.to_string(),
            kind: FileKind::Regular,
        })
    }

    fn make_tree(files: &[&str]) -> FileTree {
        FileTree {
            path: PathBuf::from("/root"),
            root: Dir {
                name: "root".to_string(),
                children: files.iter().map(|n| make_file(n)).collect(),
            },
        }
    }

    #[test]
    fn diff_empty_trees_are_same() {
        let a = make_tree(&[]);
        let b = make_tree(&[]);
        assert_eq!(TreeChanges::Same, a.diff(&b).unwrap());
    }

    #[test]
    fn diff_identical_single_file_is_same() {
        let a = make_tree(&["foo.txt"]);
        let b = make_tree(&["foo.txt"]);
        assert_eq!(TreeChanges::Same, a.diff(&b).unwrap());
    }

    #[test]
    fn diff_identical_multiple_files_is_same() {
        let a = make_tree(&["a.txt", "b.txt", "c.txt"]);
        let b = make_tree(&["a.txt", "b.txt", "c.txt"]);
        assert_eq!(TreeChanges::Same, a.diff(&b).unwrap());
    }

    #[test]
    fn diff_b_has_extra_file_produces_insert() {
        let a = make_tree(&["a.txt"]);
        let b = make_tree(&["a.txt", "b.txt"]);
        assert_eq!(
            TreeChanges::Diff(vec![Change::Same, Change::Insert]),
            a.diff(&b).unwrap()
        );
    }

    #[test]
    fn diff_a_has_extra_file_produces_delete() {
        let a = make_tree(&["a.txt", "b.txt"]);
        let b = make_tree(&["a.txt"]);
        assert_eq!(
            TreeChanges::Diff(vec![Change::Same, Change::Delete]),
            a.diff(&b).unwrap()
        );
    }

    #[test]
    fn diff_completely_different_files() {
        let a = make_tree(&["a.txt"]);
        let b = make_tree(&["b.txt"]);
        assert_eq!(
            TreeChanges::Diff(vec![Change::Delete, Change::Insert]),
            a.diff(&b).unwrap()
        );
    }

    // --- deep-tree helpers ---

    fn make_dir(name: &str, files: &[&str]) -> Child {
        NodeRef::Inner(Dir {
            name: name.to_string(),
            children: files.iter().map(|n| make_file(n)).collect(),
        })
    }

    fn make_tree_with_children(children: Vec<Child>) -> FileTree {
        FileTree {
            path: PathBuf::from("/root"),
            root: Dir {
                name: "root".to_string(),
                children,
            },
        }
    }

    // --- deep-tree tests ---

    #[test]
    fn diff_identical_nested_dirs_are_same() {
        let a = make_tree_with_children(vec![make_dir("subdir", &["x.txt", "y.txt"])]);
        let b = make_tree_with_children(vec![make_dir("subdir", &["x.txt", "y.txt"])]);
        assert_eq!(TreeChanges::Same, a.diff(&b).unwrap());
    }

    #[test]
    fn diff_modified_inner_node_produces_modified() {
        // "subdir" exists in both, but b has an extra file inside
        let a = make_tree_with_children(vec![make_dir("subdir", &["x.txt"])]);
        let b = make_tree_with_children(vec![make_dir("subdir", &["x.txt", "y.txt"])]);
        assert_eq!(
            TreeChanges::Diff(vec![Change::Modified(TreeChanges::Diff(vec![
                Change::Same,
                Change::Insert,
            ]))]),
            a.diff(&b).unwrap()
        );
    }

    #[test]
    fn diff_mixed_children_partial_overlap() {
        // a: file.txt, shared_dir/ (with a.txt)
        // b: file.txt, shared_dir/ (with a.txt + b.txt), new.txt
        let a = make_tree_with_children(vec![
            make_file("file.txt"),
            make_dir("shared_dir", &["a.txt"]),
        ]);
        let b = make_tree_with_children(vec![
            make_file("file.txt"),
            make_dir("shared_dir", &["a.txt", "b.txt"]),
            make_file("new.txt"),
        ]);
        // After sorting by name: file.txt, new.txt (insert), shared_dir (modified)
        // Sorted order: file.txt < new.txt < shared_dir
        assert_eq!(
            TreeChanges::Diff(vec![
                Change::Same,   // file.txt
                Change::Insert, // new.txt
                Change::Modified(TreeChanges::Diff(vec![
                    Change::Same,   // a.txt
                    Change::Insert, // b.txt
                ])), // shared_dir
            ]),
            a.diff(&b).unwrap()
        );
    }

    #[test]
    fn diff_dir_deleted_entirely() {
        let a = make_tree_with_children(vec![make_file("keep.txt"), make_dir("gone", &["x.txt"])]);
        let b = make_tree_with_children(vec![make_file("keep.txt")]);
        assert_eq!(
            TreeChanges::Diff(vec![Change::Delete, Change::Same]),
            a.diff(&b).unwrap()
        );
    }
}
