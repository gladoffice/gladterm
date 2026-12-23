// Added by GladTerm. AT-SPI clients remember that an object has gone. GPUI
// gives an element the same node ID when it returns, and Orca then ignores it.
use accesskit::{ActionHandler, ActionRequest, NodeId, Role, TreeUpdate};
use std::{
    collections::{HashMap, HashSet},
    ops::{Deref, DerefMut},
    sync::{Arc, Mutex},
};

/// The IDs of GPUI by the new IDs that clients know.
type Originals = Arc<Mutex<HashMap<NodeId, NodeId>>>;

/// An adapter in which every returning node is a new object.
pub(crate) struct Adapter {
    adapter: accesskit_unix::Adapter,
    nodes: Nodes,
}

impl Adapter {
    pub(crate) fn new(
        activation: impl 'static + accesskit::ActivationHandler + Send,
        action: impl 'static + ActionHandler + Send,
        deactivation: impl 'static + accesskit::DeactivationHandler + Send,
    ) -> Self {
        let nodes = Nodes::default();
        let action = Actions(action, nodes.originals.clone());
        Self {
            adapter: accesskit_unix::Adapter::new(activation, action, deactivation),
            nodes,
        }
    }

    /// Send the whole tree of a window.
    pub(crate) fn update(&mut self, mut tree: TreeUpdate) {
        let nodes = &mut self.nodes;
        self.adapter.update_if_active(|| {
            nodes.rename(&mut tree);
            tree
        });
    }
}

impl Deref for Adapter {
    type Target = accesskit_unix::Adapter;

    fn deref(&self) -> &Self::Target {
        &self.adapter
    }
}

impl DerefMut for Adapter {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.adapter
    }
}

struct Actions<A>(A, Originals);

impl<A: ActionHandler> ActionHandler for Actions<A> {
    fn do_action(&mut self, mut request: ActionRequest) {
        if let Some(id) = self.1.lock().unwrap().get(&request.target_node) {
            request.target_node = *id;
        }
        self.0.do_action(request);
    }
}

#[derive(Default)]
struct Nodes {
    shown: HashSet<NodeId>,
    gone: HashSet<NodeId>,
    renamed: HashMap<NodeId, NodeId>,
    originals: Originals,
    count: u64,
}

impl Nodes {
    fn rename(&mut self, tree: &mut TreeUpdate) {
        // Runs of text are not objects of their own.
        let shown: HashSet<_> = (tree.nodes.iter())
            .filter(|(_, node)| node.role() != Role::TextRun)
            .map(|(id, _)| *id)
            .collect();
        self.gone.extend(self.shown.difference(&shown));
        for id in shown.difference(&self.shown) {
            if self.gone.remove(id) {
                // GPUI hashes its IDs, so the highest numbers are free.
                let new = NodeId(u64::MAX - self.count);
                self.count += 1;
                let mut originals = self.originals.lock().unwrap();
                if let Some(old) = self.renamed.insert(*id, new) {
                    originals.remove(&old);
                }
                originals.insert(new, *id);
            }
        }
        self.shown = shown;
        if self.renamed.is_empty() {
            return;
        }
        let name = |id: NodeId| self.renamed.get(&id).copied().unwrap_or(id);
        for (id, node) in &mut tree.nodes {
            *id = name(*id);
            if node.children().iter().any(|id| name(*id) != *id) {
                node.set_children(
                    node.children()
                        .iter()
                        .copied()
                        .map(name)
                        .collect::<Vec<_>>(),
                );
            }
        }
        tree.focus = name(tree.focus);
    }
}
