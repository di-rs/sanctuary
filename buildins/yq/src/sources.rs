use granit_parser::{Event, ScalarStyle};
use std::collections::HashMap;

// PyYAML 6.0.4 elides the same source key when flattening merge donors. An
// alias reuses its scalar. CPython also reuses empty and one-character Latin-1
// strings, irrespective of how those scalars will be typed as YAML keys.
#[derive(Clone, Copy, Eq, Hash, PartialEq)]
pub enum KeyId {
    Empty,
    Latin1(char),
    Node(usize),
}

enum Node {
    Scalar(KeyId),
    Children(Vec<usize>),
}

#[derive(Default)]
pub struct Sources {
    nodes: Vec<Node>,
    roots: Vec<usize>,
    stack: Vec<usize>,
    anchors: HashMap<usize, usize>,
}

impl Sources {
    fn attach(&mut self, node: usize) {
        if let Some(parent) = self.stack.last() {
            if let Some(Node::Children(children)) = self.nodes.get_mut(*parent) {
                children.push(node);
            }
        } else {
            self.roots.push(node);
        }
    }

    pub fn observe(&mut self, event: &Event<'_>) {
        let collection = matches!(
            event,
            Event::MappingStart { .. } | Event::SequenceStart { .. }
        );
        let (node, anchor) = match event {
            Event::DocumentStart { .. } => {
                self.anchors.clear();
                return;
            }
            Event::Alias { anchor_id, .. } => {
                if let Some(&node) = self.anchors.get(anchor_id) {
                    self.attach(node);
                }
                return;
            }
            Event::Scalar {
                value,
                style,
                anchor_id,
                ..
            } => {
                let mut chars = value.chars();
                let id = match (style, chars.next(), chars.next()) {
                    (ScalarStyle::Plain { implicit: true, .. }, ..) | (_, None, _) => KeyId::Empty,
                    (_, Some(c), None) if u32::from(c) <= 255 => KeyId::Latin1(c),
                    _ => KeyId::Node(self.nodes.len()),
                };
                (Node::Scalar(id), *anchor_id)
            }
            Event::MappingStart { anchor_id, .. } | Event::SequenceStart { anchor_id, .. } => {
                (Node::Children(Vec::new()), *anchor_id)
            }
            Event::MappingEnd { .. } | Event::SequenceEnd { .. } => {
                self.stack.pop();
                return;
            }
            _ => return,
        };
        let id = self.nodes.len();
        self.nodes.push(node);
        self.attach(id);
        if anchor != 0 {
            self.anchors.insert(anchor, id);
        }
        if collection {
            self.stack.push(id);
        }
    }

    pub fn root(&self, document: usize) -> Option<usize> {
        self.roots.get(document).copied()
    }
    pub fn child(&self, parent: Option<usize>, index: usize) -> Option<usize> {
        let Node::Children(children) = self.nodes.get(parent?)? else {
            return None;
        };
        children.get(index).copied()
    }
    pub fn key(&self, node: Option<usize>) -> Option<KeyId> {
        let Node::Scalar(id) = self.nodes.get(node?)? else {
            return None;
        };
        Some(*id)
    }
}
