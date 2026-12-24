// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at http://mozilla.org/MPL/2.0/.

use zen_core::split::{Direction, GridType, Inset, Node, Side, calculate_layout_tree};

fn ids(names: &[&str]) -> Vec<String> {
    names.iter().map(|s| (*s).to_owned()).collect()
}

#[test]
fn rejects_out_of_range_tab_counts() {
    assert!(calculate_layout_tree(&ids(&[]), GridType::Grid).is_err());
    assert!(calculate_layout_tree(&ids(&["a"]), GridType::Grid).is_err());
    assert!(calculate_layout_tree(&ids(&["a", "b", "c", "d", "e"]), GridType::Grid).is_err());
}

#[test]
fn calculates_grid_vsep_and_hsep_trees() {
    let two = calculate_layout_tree(&ids(&["a", "b"]), GridType::Grid).unwrap();
    assert!(matches!(
        two,
        Node::Splitter { direction: Direction::Row, ref children, .. } if children.len() == 2
    ));

    let vsep = calculate_layout_tree(&ids(&["a", "b", "c"]), GridType::Vsep).unwrap();
    let v_layout = vsep.arrange();
    assert_eq!(v_layout.panes.len(), 3);
    assert_eq!(v_layout.splitters.len(), 2);
    assert_eq!(v_layout.splitters[0].orient, "vertical");

    let hsep = calculate_layout_tree(&ids(&["a", "b"]), GridType::Hsep).unwrap();
    let h_layout = hsep.arrange();
    assert_eq!(h_layout.splitters[0].orient, "horizontal");
    assert_eq!(
        h_layout.panes[1].inset,
        Inset {
            top: 50.0,
            right: 0.0,
            bottom: 0.0,
            left: 0.0
        }
    );

    let three = calculate_layout_tree(&ids(&["a", "b", "c"]), GridType::Grid).unwrap();
    let layout = three.arrange();
    assert_eq!(layout.panes[0].tab_id, "a");
    assert_eq!(
        layout.panes[1].inset,
        Inset {
            top: 50.0,
            right: 50.0,
            bottom: 0.0,
            left: 0.0
        }
    );
    assert_eq!(
        layout.panes[2].inset,
        Inset {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: 50.0
        }
    );

    let four = calculate_layout_tree(&ids(&["a", "b", "c", "d"]), GridType::Grid).unwrap();
    assert_eq!(four.arrange().panes.len(), 4);
    assert_eq!(four.arrange().splitters.len(), 3);
}

#[test]
fn resize_cascades_and_clamps_without_raising_undersized_panes() {
    let mut tree = calculate_layout_tree(&ids(&["a", "b", "c"]), GridType::Vsep).unwrap();
    tree.resize(&[], 0, 65.0, 10.0).unwrap();
    let layout = tree.arrange();
    assert!(
        (layout.panes[0].inset.right - (100.0 - (100.0 / 3.0 + 46.666666666666664))).abs() < 1e-6
    );
    if let Node::Splitter { children, .. } = &tree {
        assert!((children[1].size_in_parent() - 10.0).abs() < 1e-9);
        assert!((children[2].size_in_parent() - 10.0).abs() < 1e-9);
        assert!((children[0].size_in_parent() - 80.0).abs() < 1e-9);
    } else {
        panic!("expected splitter");
    }

    let mut undersized = Node::Splitter {
        direction: Direction::Row,
        size_in_parent: 100.0,
        children: vec![
            Node::Leaf {
                tab_id: "a".into(),
                size_in_parent: 5.0,
            },
            Node::Leaf {
                tab_id: "b".into(),
                size_in_parent: 45.0,
            },
            Node::Leaf {
                tab_id: "c".into(),
                size_in_parent: 50.0,
            },
        ],
    };
    undersized.resize(&[], 0, -20.0, 10.0).unwrap();
    if let Node::Splitter { children, .. } = undersized {
        assert_eq!(children[0].size_in_parent(), 5.0);
        assert_eq!(children[1].size_in_parent(), 45.0);
    }
}

#[test]
fn move_pane_handles_center_swap_reorder_cross_axis_and_collapse() {
    let mut tree = calculate_layout_tree(&ids(&["a", "b", "c"]), GridType::Grid).unwrap();
    tree.move_pane("b", "c", Side::Center).unwrap();
    let panes = tree.arrange().panes;
    assert_eq!(panes[1].tab_id, "c");
    assert_eq!(panes[2].tab_id, "b");

    // Moving "a" to the right of "b" collapses the left column and leaves a row.
    tree.move_pane("a", "b", Side::Right).unwrap();
    assert!(matches!(
        tree,
        Node::Splitter { direction: Direction::Row, ref children, .. } if children.len() == 3
    ));
    let ordered: Vec<_> = tree.arrange().panes.into_iter().map(|p| p.tab_id).collect();
    assert_eq!(ordered, vec!["c", "b", "a"]);

    // Same-parent reorder preserves slot sizes.
    let mut row = Node::Splitter {
        direction: Direction::Row,
        size_in_parent: 100.0,
        children: vec![
            Node::Leaf {
                tab_id: "x".into(),
                size_in_parent: 20.0,
            },
            Node::Leaf {
                tab_id: "y".into(),
                size_in_parent: 80.0,
            },
        ],
    };
    row.move_pane("x", "y", Side::Right).unwrap();
    if let Node::Splitter { children, .. } = &row {
        assert_eq!(children[0].size_in_parent(), 20.0);
        assert_eq!(children[1].size_in_parent(), 80.0);
    }
    let ordered: Vec<_> = row.arrange().panes.into_iter().map(|p| p.tab_id).collect();
    assert_eq!(ordered, vec!["y", "x"]);

    // Cross-axis split within same parent.
    row.move_pane("y", "x", Side::Top).unwrap();
    assert!(matches!(
        row,
        Node::Splitter { direction: Direction::Column, ref children, .. } if children.len() == 2
    ));
}
