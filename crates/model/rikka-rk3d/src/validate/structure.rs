use rustc_hash::{FxHashMap, FxHashSet};

use super::index::Index;
use super::report::{Problem, Report};
use crate::document::{Constraint, Document, Rule, Swing};
use crate::key::Key;
use crate::reference::{ElementRef, Owner, PartRef, Scope};
use crate::store::layout;
use crate::visit::{self, ElementKind, Reference, Site};

const DEEPEST_OUTFIT: usize = 16;

pub(super) fn check(document: &Document, index: &Index, report: &mut Report) {
    references(document, index, report);
    keys(document, report);
    bones(index, report);
    outfits(document, report);
    constraints(document, report);
    expressions(document, report);
    follows(document, report);
    swings(document, index, report);
    constructions(document, report);
}

fn constructions(document: &Document, report: &mut Report) {
    let modifiers = |place: &PartRef| {
        document
            .part(place)
            .and_then(|part| part.construction.as_ref())
            .into_iter()
            .flat_map(|construction| &construction.modifiers)
    };
    let next = |place: &PartRef| {
        modifiers(place)
            .filter_map(|modifier| modifier.operation.part().cloned())
            .collect()
    };
    for (place, _) in document.parts() {
        let keys = modifiers(&place).map(|modifier| &modifier.key);
        unique(report, &layout::part(&place), "modifiers", keys);
    }
    for place in cyclic(document.parts().map(|(place, _)| place), next) {
        let reason = "the mesh is made from itself";
        report.add(
            Problem::Cycle,
            &layout::part(&place),
            "construction",
            reason,
        );
    }
}

fn references(document: &Document, index: &Index, report: &mut Report) {
    let mut walked = document.clone();
    visit::visit(&mut walked, &mut |site, reference| {
        if !index.resolves(&site.home, &reference) {
            report.add(
                Problem::BrokenReference,
                &site.document,
                &site.subject,
                format!("{} does not exist", name(&reference)),
            );
        } else if let Some(reason) = out_of_reach(index, site, &reference) {
            report.add(
                Problem::BrokenReference,
                &site.document,
                &site.subject,
                reason,
            );
        }
        true
    });
}

fn name(reference: &Reference<'_>) -> String {
    match reference {
        Reference::Element(kind, element) => {
            let kind = match kind {
                ElementKind::Bone => "bone",
                ElementKind::Morph => "morph",
                ElementKind::Material => "material",
                ElementKind::Image => "image",
                ElementKind::Region => "region",
                ElementKind::Collider => "collider",
                ElementKind::MmdBody => "rigid body",
                ElementKind::Control => "shape or morph",
            };
            format!("{kind} \"{element}\"")
        }
        Reference::Part(part) => format!("part \"{part}\""),
        Reference::Selection(selection) => format!("region \"{selection}\""),
        Reference::Expression(key) => format!("expression \"{key}\""),
        Reference::Shape(key) => format!("shape \"{key}\""),
        Reference::Outfit(key) => format!("outfit \"{key}\""),
        Reference::Level(key) => format!("level \"{key}\""),
        Reference::Slot(_, key) => format!("material slot \"{key}\""),
    }
}

fn out_of_reach(index: &Index, site: &Site, reference: &Reference<'_>) -> Option<String> {
    let (Scope::Part(part), Reference::Element(ElementKind::Bone, bone)) = (&site.home, reference)
    else {
        return match (&site.home, reference) {
            (Scope::Owner(Owner::Body), Reference::Element(ElementKind::Bone, bone))
                if site.document == layout::SKELETON && matches!(bone.scope, Scope::Part(_)) =>
            {
                Some(format!("the skeleton depends on bone \"{bone}\" of a part"))
            }
            _ => None,
        };
    };
    let Scope::Part(holder) = &bone.scope else {
        return None;
    };
    let is_reachable = holder == part
        || site.subject == "expect"
        || index
            .required
            .get(part)
            .is_some_and(|required| required.contains(holder));
    (!is_reachable).then(|| format!("bone \"{bone}\" is in a part that is not required"))
}

fn unique<'k>(
    report: &mut Report,
    document: &str,
    what: &str,
    keys: impl IntoIterator<Item = &'k Key>,
) {
    let mut seen = FxHashSet::default();
    for key in keys {
        if !seen.insert(key) {
            let reason = format!("two {what} have this key");
            report.add(Problem::DuplicateKey, document, key, reason);
        }
    }
}

fn keys(document: &Document, report: &mut Report) {
    let skeleton = &document.body.skeleton;
    let place = layout::SKELETON;
    unique(
        report,
        place,
        "bones",
        skeleton.bones.iter().map(|bone| &bone.key),
    );
    unique(
        report,
        place,
        "constraints",
        skeleton
            .constraints
            .iter()
            .map(|constraint| &constraint.key),
    );
    unique(
        report,
        place,
        "colliders",
        skeleton.colliders.iter().map(|collider| &collider.key),
    );
    let expressions = &document.body.expressions;
    unique(
        report,
        layout::EXPRESSIONS,
        "expressions",
        expressions.iter().map(|expression| &expression.key),
    );
    if let Some(engine) = &document.targets.engine {
        let keys = engine.collisions.iter().map(|collision| &collision.key);
        unique(report, layout::ENGINE, "collision shapes", keys);
    }
    for (part, held) in document.parts() {
        let place = &layout::part(&part);
        let held = &held.definition;
        let slots = held.materials.iter().map(|slot| &slot.key);
        unique(report, place, "material slots", slots);
        unique(
            report,
            place,
            "bones",
            held.bones.iter().map(|bone| &bone.key),
        );
        let constraints = held.constraints.iter().map(|constraint| &constraint.key);
        unique(report, place, "constraints", constraints);
        let colliders = held.colliders.iter().map(|collider| &collider.key);
        unique(report, place, "colliders", colliders);
        unique(
            report,
            place,
            "swings",
            held.swings.iter().map(|swing| &swing.key),
        );
        let contacts = held.contacts.iter().map(|contact| &contact.key);
        unique(report, place, "contacts", contacts);
        if let Some(mmd) = &held.targets.mmd {
            unique(
                report,
                place,
                "rigid bodies",
                mmd.bodies.iter().map(|body| &body.key),
            );
            unique(
                report,
                place,
                "joints",
                mmd.joints.iter().map(|joint| &joint.key),
            );
            let soft_bodies = mmd.soft_bodies.iter().map(|body| &body.key);
            unique(report, place, "soft bodies", soft_bodies);
        }
    }
}

fn cyclic<N: Clone + Eq + std::hash::Hash>(
    nodes: impl IntoIterator<Item = N>,
    next: impl Fn(&N) -> Vec<N>,
) -> Vec<N> {
    #[derive(PartialEq)]
    enum Mark {
        Open,
        Done,
    }
    enum Step<N> {
        Enter(N),
        Leave(N),
    }
    let mut marks: FxHashMap<N, Mark> = FxHashMap::default();
    let mut found = Vec::new();
    for node in nodes {
        let mut stack = vec![Step::Enter(node)];
        while let Some(step) = stack.pop() {
            match step {
                Step::Leave(node) => {
                    marks.insert(node, Mark::Done);
                }
                Step::Enter(node) => match marks.get(&node) {
                    Some(Mark::Open) => found.push(node),
                    Some(Mark::Done) => {}
                    None => {
                        marks.insert(node.clone(), Mark::Open);
                        let following = next(&node);
                        stack.push(Step::Leave(node));
                        stack.extend(following.into_iter().map(Step::Enter));
                    }
                },
            }
        }
    }
    found
}

fn document_of(element: &ElementRef) -> String {
    match &element.scope {
        Scope::Part(part) => layout::part(part),
        Scope::Local | Scope::Owner(_) => layout::SKELETON.to_owned(),
    }
}

fn bones(index: &Index, report: &mut Report) {
    let mut bones: Vec<&ElementRef> = index.parents.keys().collect();
    bones.sort_unstable();
    let parent = |bone: &&ElementRef| {
        index
            .parents
            .get(*bone)
            .and_then(Option::as_ref)
            .and_then(|parent| index.parents.get_key_value(parent))
            .map(|(parent, _)| parent)
            .into_iter()
            .collect()
    };
    for bone in cyclic(bones, parent) {
        let reason = "the bone is its own ancestor";
        report.add(Problem::Cycle, &document_of(bone), &bone.key, reason);
    }
}

fn outfits(document: &Document, report: &mut Report) {
    if let Some(key) = document.outfits.keys().find(|key| Owner::is_reserved(key)) {
        let reason = "the key is kept for the body itself";
        report.add(Problem::InvalidValue, &layout::outfit(key), key, reason);
    }
    let parent = |key: &&Key| -> Vec<&Key> {
        document
            .outfits
            .get(*key)
            .and_then(|outfit| outfit.definition.extends.as_ref())
            .into_iter()
            .collect()
    };
    let looping = cyclic(document.outfits.keys(), parent);
    for key in &looping {
        let reason = "the outfit extends itself";
        report.add(Problem::Cycle, &layout::outfit(key), "extends", reason);
    }
    if !looping.is_empty() {
        return;
    }
    for key in document.outfits.keys() {
        let depth = std::iter::successors(Some(key), |key| parent(key).first().copied()).count();
        if depth > DEEPEST_OUTFIT {
            let reason = format!("{depth} outfits extend each other, {DEEPEST_OUTFIT} may");
            report.add(
                Problem::InvalidValue,
                &layout::outfit(key),
                "extends",
                reason,
            );
        }
    }
}

fn moved(constraint: &Constraint, home: &Scope) -> Vec<ElementRef> {
    match &constraint.rule {
        Rule::Ik { links, .. } => links.iter().map(|link| link.bone.resolved(home)).collect(),
        _ => vec![constraint.bone.resolved(home)],
    }
}

fn constraints(document: &Document, report: &mut Report) {
    let body = Scope::Owner(Owner::Body);
    let all: Vec<(Scope, &Constraint)> = document
        .body
        .skeleton
        .constraints
        .iter()
        .map(|constraint| (body.clone(), constraint))
        .chain(document.parts().flat_map(|(part, held)| {
            held.definition
                .constraints
                .iter()
                .map(move |constraint| (Scope::Part(part.clone()), constraint))
        }))
        .filter(|(_, constraint)| constraint.enabled)
        .collect();
    let mut movers: FxHashMap<ElementRef, Vec<usize>> = FxHashMap::default();
    for (at, (home, constraint)) in all.iter().enumerate() {
        for bone in moved(constraint, home) {
            movers.entry(bone).or_default().push(at);
        }
    }
    let next = |&at: &usize| -> Vec<usize> {
        let (home, constraint) = &all[at];
        constraint
            .rule
            .sources()
            .into_iter()
            .filter_map(|source| movers.get(&source.resolved(home)))
            .flatten()
            .copied()
            .filter(|&other| all[other].1.stage == constraint.stage)
            .collect()
    };
    for at in cyclic(0..all.len(), next) {
        let (home, constraint) = &all[at];
        let place = ElementRef {
            scope: home.clone(),
            key: constraint.key.clone(),
        };
        let reason = "the constraint depends on its own result";
        report.add(
            Problem::Cycle,
            &document_of(&place),
            &constraint.key,
            reason,
        );
    }
}

fn expressions(document: &Document, report: &mut Report) {
    let held: FxHashMap<&Key, _> = document
        .body
        .expressions
        .iter()
        .map(|expression| (&expression.key, expression))
        .collect();
    let next = |key: &&Key| -> Vec<&Key> {
        held.get(*key)
            .map(|expression| {
                expression
                    .expressions
                    .iter()
                    .map(|bind| &bind.expression)
                    .collect()
            })
            .unwrap_or_default()
    };
    let keys = document.body.expressions.iter().map(|held| &held.key);
    for key in cyclic(keys, next) {
        let reason = "the expression includes itself";
        report.add(Problem::Cycle, layout::EXPRESSIONS, key, reason);
    }
}

fn follows(document: &Document, report: &mut Report) {
    let mut sources: FxHashMap<ElementRef, ElementRef> = FxHashMap::default();
    for (part, held) in document.parts() {
        let home = Scope::Part(part.clone());
        for (morph, source) in &held.definition.follows {
            if morph.scope != Scope::Local {
                let reason = "only the part's own morphs follow others";
                report.add(Problem::InvalidValue, &layout::part(&part), morph, reason);
            }
            sources.insert(morph.resolved(&home), source.resolved(&home));
        }
    }
    let mut morphs: Vec<ElementRef> = sources.keys().cloned().collect();
    morphs.sort_unstable();
    let next = |morph: &ElementRef| sources.get(morph).cloned().into_iter().collect();
    for morph in cyclic(morphs, next) {
        let reason = "the morph follows itself";
        report.add(Problem::Cycle, &document_of(&morph), &morph.key, reason);
    }
}

fn swings(document: &Document, index: &Index, report: &mut Report) {
    for (part, held) in document.parts() {
        for swing in &held.definition.swings {
            check_swing(index, &part, swing, report);
        }
    }
}

fn check_swing(index: &Index, part: &PartRef, swing: &Swing, report: &mut Report) {
    let home = Scope::Part(part.clone());
    let place = layout::part(part);
    let joints: Vec<ElementRef> = swing
        .joints
        .iter()
        .map(|joint| joint.bone.resolved(&home))
        .collect();
    let Some(root) = joints.first() else {
        let reason = "the swing has no joints";
        return report.add(Problem::InvalidValue, &place, &swing.key, reason);
    };
    let distinct: FxHashSet<&ElementRef> = joints.iter().collect();
    if distinct.len() != joints.len() {
        let reason = "the swing lists a bone twice";
        report.add(Problem::InvalidValue, &place, &swing.key, reason);
    }
    let limit = index.parents.len();
    for joint in &joints[1..] {
        let reaches_root = std::iter::successors(Some(joint), |bone| {
            index.parents.get(*bone).and_then(Option::as_ref)
        })
        .take(limit)
        .any(|bone| bone == root);
        if !reaches_root {
            let reason = format!("bone \"{joint}\" is not below the root of the swing");
            report.add(Problem::InvalidValue, &place, &swing.key, reason);
        }
    }
}
