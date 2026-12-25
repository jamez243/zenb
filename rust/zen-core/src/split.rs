// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

//! Split-view layout tree construction, geometry, resizing, and pane moves.

use serde::{Deserialize, Serialize};

pub const MAX_TABS: usize = 4;

fn default_size() -> f64 {
    100.0
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GridType {
    Grid,
    Vsep,
    Hsep,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    Row,
    Column,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
    Center,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Node {
    #[serde(rename_all = "camelCase")]
    Leaf { tab_id: String, size_in_parent: f64 },
    #[serde(rename_all = "camelCase")]
    Splitter {
        direction: Direction,
        #[serde(default = "default_size")]
        size_in_parent: f64,
        children: Vec<Node>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Inset {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

impl Inset {
    pub const FULL: Self = Self {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: 0.0,
    };
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NodeInset {
    pub path: Vec<usize>,
    pub inset: Inset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaneLayout {
    pub tab_id: String,
    pub inset: Inset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SplitterLayout {
    pub path: Vec<usize>,
    pub index: usize,
    pub orient: String,
    pub inset: Inset,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Arrangement {
    pub nodes: Vec<NodeInset>,
    pub panes: Vec<PaneLayout>,
    pub splitters: Vec<SplitterLayout>,
}

fn clean_zero(value: f64) -> f64 {
    if value == 0.0 { 0.0 } else { value }
}

fn clean_inset(inset: Inset) -> Inset {
    Inset {
        top: clean_zero(inset.top),
        right: clean_zero(inset.right),
        bottom: clean_zero(inset.bottom),
        left: clean_zero(inset.left),
    }
}

pub fn resize_sizes(
    original: &[f64],
    index: usize,
    movement: f64,
    minimum: f64,
) -> Result<Vec<f64>, &'static str> {
    if !movement.is_finite() || !minimum.is_finite() {
        return Err("resize values must be finite");
    }
    if index + 1 >= original.len() {
        return Err("splitter index out of bounds");
    }
    let mut updated = original.to_vec();
    let magnitude = movement.abs();
    let mut reducing = magnitude;

    if movement < 0.0 {
        for i in (0..=index).rev() {
            let current = original[i];
            if current <= minimum {
                continue;
            }
            let new_size = minimum.max(current - reducing);
            updated[i] = new_size;
            reducing -= current - new_size;
            if reducing <= 0.0 {
                break;
            }
        }
        let increasing = magnitude - reducing;
        updated[index + 1] = original[index + 1] + increasing;
    } else {
        for i in (index + 1)..original.len() {
            let current = original[i];
            if current <= minimum {
                continue;
            }
            let new_size = minimum.max(current - reducing);
            updated[i] = new_size;
            reducing -= current - new_size;
            if reducing <= 0.0 {
                break;
            }
        }
        let increasing = magnitude - reducing;
        updated[index] = original[index] + increasing;
    }
    Ok(updated)
}

pub fn calculate_layout_tree(tabs: &[String], grid_type: GridType) -> Result<Node, &'static str> {
    if tabs.len() < 2 {
        return Err("split view requires at least 2 tabs");
    }
    if tabs.len() > MAX_TABS {
        return Err("split view supports at most 4 tabs");
    }
    if grid_type == GridType::Vsep || (tabs.len() == 2 && grid_type == GridType::Grid) {
        let size = 100.0 / tabs.len() as f64;
        return Ok(Node::Splitter {
            direction: Direction::Row,
            size_in_parent: 100.0,
            children: tabs
                .iter()
                .map(|tab_id| Node::Leaf {
                    tab_id: tab_id.clone(),
                    size_in_parent: size,
                })
                .collect(),
        });
    }
    if grid_type == GridType::Hsep {
        let size = 100.0 / tabs.len() as f64;
        return Ok(Node::Splitter {
            direction: Direction::Column,
            size_in_parent: 100.0,
            children: tabs
                .iter()
                .map(|tab_id| Node::Leaf {
                    tab_id: tab_id.clone(),
                    size_in_parent: size,
                })
                .collect(),
        });
    }
    let row_width = 100.0 / tabs.len().div_ceil(2) as f64;
    let mut children = Vec::new();
    let mut iter = tabs.chunks_exact(2);
    for pair in iter.by_ref() {
        children.push(Node::Splitter {
            direction: Direction::Column,
            size_in_parent: row_width,
            children: vec![
                Node::Leaf {
                    tab_id: pair[0].clone(),
                    size_in_parent: 50.0,
                },
                Node::Leaf {
                    tab_id: pair[1].clone(),
                    size_in_parent: 50.0,
                },
            ],
        });
    }
    if let [last] = iter.remainder() {
        children.push(Node::Leaf {
            tab_id: last.clone(),
            size_in_parent: row_width,
        });
    }
    Ok(Node::Splitter {
        direction: Direction::Row,
        size_in_parent: 100.0,
        children,
    })
}

impl Node {
    pub fn size_in_parent(&self) -> f64 {
        match self {
            Node::Leaf { size_in_parent, .. } | Node::Splitter { size_in_parent, .. } => {
                *size_in_parent
            }
        }
    }

    pub fn set_size(&mut self, size: f64) {
        match self {
            Node::Leaf { size_in_parent, .. } | Node::Splitter { size_in_parent, .. } => {
                *size_in_parent = size;
            }
        }
    }

    pub fn arrange(&self) -> Arrangement {
        self.arrange_from(Inset::FULL)
    }

    pub fn arrange_from(&self, root_inset: Inset) -> Arrangement {
        let mut out = Arrangement {
            nodes: Vec::new(),
            panes: Vec::new(),
            splitters: Vec::new(),
        };
        let mut path = Vec::new();
        self.arrange_into(clean_inset(root_inset), &mut path, &mut out);
        out
    }

    fn arrange_into(&self, inset: Inset, path: &mut Vec<usize>, out: &mut Arrangement) {
        let inset = clean_inset(inset);
        out.nodes.push(NodeInset {
            path: path.clone(),
            inset,
        });
        match self {
            Node::Leaf { tab_id, .. } => {
                out.panes.push(PaneLayout {
                    tab_id: tab_id.clone(),
                    inset,
                });
            }
            Node::Splitter {
                direction,
                children,
                ..
            } => {
                let width_ratio = (100.0 - inset.right - inset.left) / 100.0;
                let height_ratio = (100.0 - inset.bottom - inset.top) / 100.0;
                let splitters_needed = children.len().saturating_sub(1);
                let mut left_offset = inset.left;
                let mut top_offset = inset.top;

                for (i, child) in children.iter().enumerate() {
                    let width_in_parent = if *direction == Direction::Row {
                        child.size_in_parent()
                    } else {
                        100.0
                    };
                    let height_in_parent = if *direction == Direction::Column {
                        child.size_in_parent()
                    } else {
                        100.0
                    };
                    let child_inset = clean_inset(Inset {
                        top: top_offset,
                        right: 100.0 - (left_offset + width_in_parent * width_ratio),
                        bottom: 100.0 - (top_offset + height_in_parent * height_ratio),
                        left: left_offset,
                    });
                    path.push(i);
                    child.arrange_into(child_inset, path, out);
                    path.pop();

                    if *direction == Direction::Column {
                        top_offset += child.size_in_parent() * height_ratio;
                    } else {
                        left_offset += child.size_in_parent() * width_ratio;
                    }

                    if i < splitters_needed {
                        let (orient, splitter_inset) = if *direction == Direction::Column {
                            (
                                "horizontal".to_owned(),
                                clean_inset(Inset {
                                    top: 100.0 - child_inset.bottom,
                                    right: child_inset.right,
                                    bottom: 0.0,
                                    left: child_inset.left,
                                }),
                            )
                        } else {
                            (
                                "vertical".to_owned(),
                                clean_inset(Inset {
                                    top: child_inset.top,
                                    right: 0.0,
                                    bottom: child_inset.bottom,
                                    left: 100.0 - child_inset.right,
                                }),
                            )
                        };
                        out.splitters.push(SplitterLayout {
                            path: path.clone(),
                            index: i,
                            orient,
                            inset: splitter_inset,
                        });
                    }
                }
            }
        }
    }

    pub fn resize(
        &mut self,
        path: &[usize],
        index: usize,
        movement: f64,
        minimum: f64,
    ) -> Result<(), &'static str> {
        let children = self.splitter_children_mut(path)?;
        let original: Vec<f64> = children.iter().map(Node::size_in_parent).collect();
        let updated = resize_sizes(&original, index, movement, minimum)?;
        for (child, size) in children.iter_mut().zip(updated) {
            child.set_size(size);
        }
        Ok(())
    }

    pub fn move_pane(&mut self, tab: &str, target: &str, side: Side) -> Result<(), &'static str> {
        let tab_path = self.find_leaf_path(tab).ok_or("tab not found")?;
        let target_path = self.find_leaf_path(target).ok_or("target not found")?;
        if tab == target {
            return Ok(());
        }
        let Some((tab_idx, tab_parent)) = tab_path.split_last() else {
            return Err("cannot move root pane");
        };
        let Some((target_idx, target_parent)) = target_path.split_last() else {
            return Err("cannot move relative to root pane");
        };
        let side_dir = match side {
            Side::Left | Side::Right => Some(Direction::Row),
            Side::Top | Side::Bottom => Some(Direction::Column),
            Side::Center => None,
        };

        if tab_parent != target_parent {
            if side == Side::Center {
                self.swap_leaf_ids(&tab_path, &target_path)?;
                return Ok(());
            }
            let removed = self.remove_leaf(&tab_path)?;
            let new_target_path = self.find_leaf_path(target).ok_or("target not found")?;
            return self.split_into(&new_target_path, removed, side, 0.5);
        }

        let parent_dir = self.splitter_direction(tab_parent)?;
        if let Some(direction) = side_dir
            && direction != parent_dir
        {
            let removed = self.remove_leaf(&tab_path)?;
            let new_target_path = self.find_leaf_path(target).ok_or("target not found")?;
            return self.split_into(&new_target_path, removed, side, 0.5);
        }

        let children = self.splitter_children_mut(tab_parent)?;
        let sizes: Vec<f64> = children.iter().map(Node::size_in_parent).collect();
        let after = matches!(side, Side::Right | Side::Bottom)
            || (side == Side::Center && *tab_idx < *target_idx);
        let moving = children.remove(*tab_idx);
        let adjusted_target = if *tab_idx < *target_idx {
            *target_idx - 1
        } else {
            *target_idx
        };
        children.insert(adjusted_target + usize::from(after), moving);
        for (child, size) in children.iter_mut().zip(sizes) {
            child.set_size(size);
        }
        Ok(())
    }

    fn node_at(&self, path: &[usize]) -> Option<&Node> {
        let mut current = self;
        for &idx in path {
            match current {
                Node::Splitter { children, .. } => current = children.get(idx)?,
                Node::Leaf { .. } => return None,
            }
        }
        Some(current)
    }

    fn node_at_mut(&mut self, path: &[usize]) -> Option<&mut Node> {
        let mut current = self;
        for &idx in path {
            match current {
                Node::Splitter { children, .. } => current = children.get_mut(idx)?,
                Node::Leaf { .. } => return None,
            }
        }
        Some(current)
    }

    fn splitter_direction(&self, path: &[usize]) -> Result<Direction, &'static str> {
        match self.node_at(path) {
            Some(Node::Splitter { direction, .. }) => Ok(*direction),
            _ => Err("expected splitter node"),
        }
    }

    fn splitter_children_mut(&mut self, path: &[usize]) -> Result<&mut Vec<Node>, &'static str> {
        match self.node_at_mut(path) {
            Some(Node::Splitter { children, .. }) => Ok(children),
            _ => Err("expected splitter node"),
        }
    }

    fn find_leaf_path(&self, tab: &str) -> Option<Vec<usize>> {
        let mut path = Vec::new();
        if self.find_leaf_path_into(tab, &mut path) {
            Some(path)
        } else {
            None
        }
    }

    fn find_leaf_path_into(&self, tab: &str, path: &mut Vec<usize>) -> bool {
        match self {
            Node::Leaf { tab_id, .. } => tab_id == tab,
            Node::Splitter { children, .. } => {
                for (i, child) in children.iter().enumerate() {
                    path.push(i);
                    if child.find_leaf_path_into(tab, path) {
                        return true;
                    }
                    path.pop();
                }
                false
            }
        }
    }

    fn swap_leaf_ids(&mut self, path_a: &[usize], path_b: &[usize]) -> Result<(), &'static str> {
        let id_a = match self.node_at(path_a) {
            Some(Node::Leaf { tab_id, .. }) => tab_id.clone(),
            _ => return Err("expected leaf node"),
        };
        let id_b = match self.node_at(path_b) {
            Some(Node::Leaf { tab_id, .. }) => tab_id.clone(),
            _ => return Err("expected leaf node"),
        };
        if let Some(Node::Leaf { tab_id, .. }) = self.node_at_mut(path_a) {
            *tab_id = id_b;
        }
        if let Some(Node::Leaf { tab_id, .. }) = self.node_at_mut(path_b) {
            *tab_id = id_a;
        }
        Ok(())
    }

    fn remove_leaf(&mut self, path: &[usize]) -> Result<Node, &'static str> {
        let Some((&child_idx, parent_path)) = path.split_last() else {
            return Err("cannot remove root node");
        };
        let (removed, remaining_len, parent_size) = {
            let parent = self.node_at_mut(parent_path).ok_or("parent not found")?;
            let Node::Splitter {
                size_in_parent,
                children,
                ..
            } = parent
            else {
                return Err("parent is not a splitter");
            };
            if child_idx >= children.len() {
                return Err("child index out of bounds");
            }
            let removed = children.remove(child_idx);
            let remaining_len = children.len();
            if remaining_len != 1 {
                let remaining_percent = 100.0 - removed.size_in_parent();
                if remaining_percent > 0.0 {
                    let scale = 100.0 / remaining_percent;
                    for child in children.iter_mut() {
                        child.set_size(child.size_in_parent() * scale);
                    }
                }
            }
            (removed, remaining_len, *size_in_parent)
        };

        if remaining_len == 1 {
            let mut leftover = {
                let children = self.splitter_children_mut(parent_path)?;
                children.pop().ok_or("missing leftover child")?
            };
            leftover.set_size(parent_size);

            if let Some((&p_idx, grandparent_path)) = parent_path.split_last() {
                let grandparent_dir = self.splitter_direction(grandparent_path)?;
                let gp_children = self.splitter_children_mut(grandparent_path)?;
                match leftover {
                    Node::Splitter {
                        direction,
                        size_in_parent,
                        children,
                    } if direction == grandparent_dir => {
                        let scale = size_in_parent / 100.0;
                        let scaled = children.into_iter().map(|mut c| {
                            c.set_size(c.size_in_parent() * scale);
                            c
                        });
                        gp_children.splice(p_idx..=p_idx, scaled);
                    }
                    other => {
                        gp_children[p_idx] = other;
                    }
                }
            } else {
                *self = leftover;
            }
        }
        Ok(removed)
    }

    fn split_into(
        &mut self,
        target_path: &[usize],
        mut inserted: Node,
        side: Side,
        ratio: f64,
    ) -> Result<(), &'static str> {
        let split_dir = if matches!(side, Side::Left | Side::Right) {
            Direction::Row
        } else {
            Direction::Column
        };
        let split_pos = usize::from(matches!(side, Side::Right | Side::Bottom));

        if let Some((&target_idx, parent_path)) = target_path.split_last()
            && self.splitter_direction(parent_path)? == split_dir
        {
            let children = self.splitter_children_mut(parent_path)?;
            let target_size = children[target_idx].size_in_parent();
            children[target_idx].set_size((1.0 - ratio) * target_size);
            inserted.set_size(ratio * target_size);
            children.insert(target_idx + split_pos, inserted);
            return Ok(());
        }

        let target_slot = self.node_at_mut(target_path).ok_or("target not found")?;
        let orig_size = target_slot.size_in_parent();
        let placeholder = Node::Leaf {
            tab_id: String::new(),
            size_in_parent: 0.0,
        };
        let mut target = std::mem::replace(target_slot, placeholder);
        target.set_size((1.0 - ratio) * 100.0);
        inserted.set_size(ratio * 100.0);
        let children = if split_pos == 0 {
            vec![inserted, target]
        } else {
            vec![target, inserted]
        };
        *target_slot = Node::Splitter {
            direction: split_dir,
            size_in_parent: orig_size,
            children,
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrange_from_records_nodes_and_offsets_subtree() {
        let tree = calculate_layout_tree(
            &["a".to_owned(), "b".to_owned(), "c".to_owned()],
            GridType::Grid,
        )
        .unwrap();
        let full = tree.arrange();
        assert_eq!(full.nodes.len(), 5);
        assert_eq!(full.nodes[0].path, Vec::<usize>::new());
        assert_eq!(full.nodes[0].inset, Inset::FULL);
        assert_eq!(
            full.panes[0].inset,
            Inset {
                top: 0.0,
                right: 50.0,
                bottom: 50.0,
                left: 0.0
            }
        );
        assert_eq!(
            full.panes[1].inset,
            Inset {
                top: 50.0,
                right: 50.0,
                bottom: 0.0,
                left: 0.0
            }
        );
        assert_eq!(
            full.panes[2].inset,
            Inset {
                top: 0.0,
                right: 0.0,
                bottom: 0.0,
                left: 50.0
            }
        );

        let sub = Node::Splitter {
            direction: Direction::Column,
            size_in_parent: 50.0,
            children: vec![
                Node::Leaf {
                    tab_id: "a".to_owned(),
                    size_in_parent: 50.0,
                },
                Node::Leaf {
                    tab_id: "b".to_owned(),
                    size_in_parent: 50.0,
                },
            ],
        };
        let arranged = sub.arrange_from(Inset {
            top: 0.0,
            right: 50.0,
            bottom: 0.0,
            left: 0.0,
        });
        assert_eq!(arranged.nodes.len(), 3);
        assert_eq!(
            arranged.panes[0].inset,
            Inset {
                top: 0.0,
                right: 50.0,
                bottom: 50.0,
                left: 0.0
            }
        );
        assert_eq!(
            arranged.panes[1].inset,
            Inset {
                top: 50.0,
                right: 50.0,
                bottom: 0.0,
                left: 0.0
            }
        );
        assert_eq!(arranged.splitters[0].orient, "horizontal");
        assert_eq!(
            arranged.splitters[0].inset,
            Inset {
                top: 50.0,
                right: 50.0,
                bottom: 0.0,
                left: 0.0
            }
        );
    }

    #[test]
    fn resize_sizes_clamps_and_cascades() {
        assert_eq!(
            resize_sizes(&[50.0, 50.0], 0, 65.0, 10.0).unwrap(),
            vec![90.0, 10.0]
        );
        assert_eq!(
            resize_sizes(&[30.0, 30.0, 40.0], 1, -35.0, 10.0).unwrap(),
            vec![15.0, 10.0, 75.0]
        );
        assert!(resize_sizes(&[50.0, 50.0], 1, 5.0, 10.0).is_err());
        assert!(resize_sizes(&[50.0, 50.0], 0, f64::NAN, 10.0).is_err());
    }
}
