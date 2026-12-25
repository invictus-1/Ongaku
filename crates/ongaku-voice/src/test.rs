//! Looks at what a reader is told, and presses as a reader does.

use egui::accesskit::{Action, ActionData, ActionRequest, Live, Node, NodeId, Role, TreeId, TreeUpdate};
use egui::{Event, FullOutput};

pub struct Told(pub TreeUpdate);

impl Told {
    pub fn new(out: &FullOutput) -> Told {
        let told = Told(out.platform_output.accesskit_update.clone().expect("nothing is told"));
        for (_, n) in &told.0.nodes {
            // Whatever Tab reaches has a name, and is of some kind.
            let fine = n.role() != Role::Unknown && !Told::name(n).is_empty();
            assert!(!n.supports_action(Action::Focus) || fine, "without a name or a kind: {n:?}\n{}", told.all_of_it());
        }
        told
    }
    /// Its name, or the words of a text.
    pub fn name(n: &Node) -> &str {
        n.label().or(n.value()).unwrap_or_default()
    }
    pub fn node(&self, id: NodeId) -> &Node {
        &self.0.nodes.iter().find(|n| n.0 == id).expect("not told").1
    }
    pub fn find(&self, role: Role, name: &str) -> Option<&(NodeId, Node)> {
        self.0.nodes.iter().find(|(_, n)| n.role() == role && Told::name(n) == name)
    }
    #[track_caller]
    pub fn get(&self, role: Role, name: &str) -> &(NodeId, Node) {
        self.find(role, name).unwrap_or_else(|| panic!("no {role:?} {name}:\n{}", self.all_of_it()))
    }
    pub fn starts(&self, role: Role, name: &str) -> Option<&(NodeId, Node)> {
        self.0.nodes.iter().find(|(_, n)| n.role() == role && Told::name(n).starts_with(name))
    }
    pub fn all(&self, role: Role) -> Vec<&Node> {
        self.0.nodes.iter().map(|n| &n.1).filter(|n| n.role() == role).collect()
    }
    pub fn live(&self, live: Live) -> Vec<&str> {
        self.0.nodes.iter().filter(|(_, n)| n.live() == Some(live)).map(|(_, n)| Told::name(n)).collect()
    }
    pub fn focus(&self) -> &Node {
        self.node(self.0.focus)
    }
    /// Every line a reader could come to, further in for each part.
    pub fn all_of_it(&self) -> String {
        fn down(t: &Told, id: NodeId, deep: usize, out: &mut String) {
            let n = t.node(id);
            let more = [n.toggled().map(|x| format!("{x:?}")), n.is_selected().map(|x| format!("selected {x}")), n.value().filter(|v| *v != Told::name(n)).map(|v| format!("= {v}")), n.live().map(|l| format!("{l:?}"))];
            let more: Vec<String> = more.into_iter().flatten().collect();
            *out += &format!("{}{:?} {} {}\n", "  ".repeat(deep), n.role(), Told::name(n), more.join(" "));
            n.children().iter().for_each(|k| down(t, *k, deep + 1, out));
        }
        let mut out = String::new();
        down(self, self.0.tree.as_ref().unwrap().root, 0, &mut out);
        out
    }
}

pub fn request(target_node: NodeId, action: Action, data: Option<ActionData>) -> Event {
    Event::AccessKitActionRequest(ActionRequest { action, target_tree: TreeId::ROOT, target_node, data })
}
