//! Authored Unity hierarchy materialized by the Rust host before prop selection.
//! Instance identity is local to a tree. A shared prefab ID does not identify a clone.
#[derive(Debug, Default)]
pub struct Tree {
    nodes: Vec<Node>,
    roots: Vec<usize>,
}
#[derive(Debug)]
struct Node {
    parent: Option<usize>,
    children: Vec<usize>,
    active: bool,
    alive: bool,
    depth: usize,
}
impl Tree {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn insert(&mut self, parent: Option<usize>, active: bool) -> Result<usize, &'static str> {
        let depth = match parent {
            Some(p) if self.alive(p) => self.nodes[p].depth + 1,
            Some(_) => return Err("invalid parent"),
            None => 0,
        };
        let id = self.nodes.len();
        self.nodes.push(Node {
            parent,
            children: Vec::new(),
            active,
            alive: true,
            depth,
        });
        if let Some(p) = parent {
            self.nodes[p].children.push(id)
        } else {
            self.roots.push(id)
        }
        Ok(id)
    }
    pub fn len(&self) -> usize {
        self.nodes.len()
    }
    pub fn alive(&self, id: usize) -> bool {
        self.nodes.get(id).map_or(false, |n| n.alive)
    }
    pub fn depth(&self, id: usize) -> Option<usize> {
        self.nodes.get(id).map(|n| n.depth)
    }
    pub fn active(&self, mut id: usize) -> bool {
        loop {
            match self.nodes.get(id) {
                Some(n) if n.alive && n.active => match n.parent {
                    Some(p) => id = p,
                    None => return true,
                },
                _ => return false,
            }
        }
    }
    pub fn apply(&mut self, id: usize, active: bool, destroy: bool) -> Result<(), &'static str> {
        let n = self.nodes.get_mut(id).ok_or("invalid target")?;
        if !n.alive {
            return Ok(());
        } // Unity null after DestroyImmediate
        if active && destroy {
            return Err("cannot activate and destroy");
        }
        n.active = active;
        if destroy {
            let mut pending = vec![id];
            while let Some(i) = pending.pop() {
                self.nodes[i].alive = false;
                pending.extend(self.nodes[i].children.iter().copied());
            }
        }
        Ok(())
    }
    /// Search in true sibling/preorder traversal, even for prefabs parented after initial room load.
    pub fn preorder(&self, include_inactive: bool) -> Vec<usize> {
        let mut out = Vec::new();
        let mut stack = self.roots.iter().rev().copied().collect::<Vec<_>>();
        while let Some(id) = stack.pop() {
            let n = &self.nodes[id];
            if !n.alive || (!include_inactive && !n.active) {
                continue;
            }
            out.push(id);
            stack.extend(n.children.iter().rev().copied());
        }
        out
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cloned_children_late_attachment_and_immediate_destruction() {
        let mut t = Tree::new();
        let a = t.insert(None, true).unwrap();
        let d = t.insert(Some(a), true).unwrap();
        let b = t.insert(None, true).unwrap();
        let new_d = t.insert(Some(d), false).unwrap();
        let vent = t.insert(Some(new_d), true).unwrap();
        assert_eq!(t.preorder(true), [a, d, new_d, vent, b]);
        assert_eq!(t.preorder(false), [a, d, b]);
        t.apply(new_d, true, false).unwrap();
        assert!(t.active(vent));
        t.apply(d, false, true).unwrap();
        t.apply(vent, true, false).unwrap();
        assert!(!t.alive(vent));
        assert_eq!(t.preorder(true), [a, b]);
    }
}
