//! What screen readers get: the list of widgets as a tree for Windows' UI Automation, through AccessKit.
use crate::ui::{Input, Node, Role};
use accesskit as ak;
use std::collections::HashMap;

pub const ROOT: ak::NodeId = ak::NodeId(1);

pub fn number(id: &str) -> ak::NodeId {
    // FNV-1a, never 0 or 1.
    ak::NodeId(id.bytes().fold(0xCBF2_9CE4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01B3)) | 2)
}

/// `s` = real pixels per unit, `edge` = real pixels between the window's corner and its content.
pub fn tree(title: &str, nodes: &[Node], focus: Option<&str>, s: f32, edge: i32) -> ak::TreeUpdate {
    let mut out = vec![];
    let mut root = ak::Node::new(ak::Role::Window);
    root.set_label(title);
    let mut seen = HashMap::new();
    let mut kids = vec![];
    for n in nodes.iter().filter(|n| !n.mouse) {
        let id = number(&n.id);
        if seen.insert(id, ()).is_some() || n.seen.w <= 0.0 && n.rect.w <= 0.0 {
            continue;
        }
        let mut k = ak::Node::new(match n.role {
            Role::Text => ak::Role::Label,
            Role::Heading => ak::Role::Heading,
            Role::Button => ak::Role::Button,
            Role::Switch => ak::Role::Switch,
            Role::Slider => ak::Role::Slider,
            Role::Radio => ak::Role::RadioButton,
            Role::Tab => ak::Role::Tab,
            Role::Link => ak::Role::Link,
            Role::Picture => ak::Role::Image,
            Role::Edit => ak::Role::TextInput,
            Role::Progress => ak::Role::ProgressIndicator,
            Role::Alert => ak::Role::Alert,
        });
        if matches!(n.role, Role::Text) {
            k.set_value(if n.value.is_empty() { n.name.clone() } else { format!("{} {}", n.name, n.value) });
        } else {
            k.set_label(n.name.clone());
            if !n.value.is_empty() {
                k.set_value(n.value.clone());
            }
        }
        if !n.hint.is_empty() {
            k.set_description(n.hint.clone());
        }
        if let Some(on) = n.on {
            if n.role == Role::Tab {
                k.set_selected(on);
            } else {
                k.set_toggled(if on { ak::Toggled::True } else { ak::Toggled::False });
            }
        }
        if let Some((v, lo, hi, step)) = n.number {
            k.set_numeric_value(v as f64);
            k.set_min_numeric_value(lo as f64);
            k.set_max_numeric_value(hi as f64);
            k.set_numeric_value_step(step as f64);
        }
        if n.off {
            k.set_disabled();
        }
        if n.role == Role::Alert {
            k.set_live(ak::Live::Polite);
        }
        if n.focusable {
            k.add_action(ak::Action::Focus);
            match n.role {
                Role::Slider => {
                    k.add_action(ak::Action::Increment);
                    k.add_action(ak::Action::Decrement);
                    k.add_action(ak::Action::SetValue);
                }
                _ => k.add_action(ak::Action::Click),
            }
        }
        let r = n.rect;
        let real = |v: f32| (v * s) as f64 + edge as f64;
        k.set_bounds(ak::Rect { x0: real(r.x), y0: real(r.y), x1: real(r.x + r.w), y1: real(r.y + r.h) });
        kids.push(id);
        out.push((id, k));
    }
    root.set_children(kids);
    let focus = focus.map(number).filter(|f| seen.contains_key(f)).unwrap_or(ROOT);
    out.insert(0, (ROOT, root));
    ak::TreeUpdate { nodes: out, tree: Some(ak::TreeInfo::new(ROOT)), tree_id: ak::TreeId::ROOT, focus }
}

/// What a screen reader asked for, as something the window understands.
pub fn asked(r: &ak::ActionRequest, nodes: &[Node]) -> Option<Input> {
    let id = nodes.iter().find(|n| number(&n.id) == r.target_node)?.id.clone();
    Some(match (r.action, &r.data) {
        (ak::Action::Click, _) => Input::Click(id),
        (ak::Action::Focus, _) => Input::Focus(id),
        (ak::Action::Increment, _) => Input::Steps(id, 1),
        (ak::Action::Decrement, _) => Input::Steps(id, -1),
        (ak::Action::SetValue, Some(ak::ActionData::NumericValue(v))) => Input::Wish(id, *v as f32),
        (ak::Action::SetValue, Some(ak::ActionData::Value(v))) => Input::Wish(id, v.trim().replace(',', ".").parse().ok()?),
        _ => return None,
    })
}
