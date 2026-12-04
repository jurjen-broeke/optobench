//! Where each source's direct light ends, and why none of it reaches a detector.
//!
//! The terms measured on a detector (focus, centring, pointing, collimation, diameter)
//! take the *direct* light only: the rays on a source's main path (generation 0, both
//! ways at a beamsplitter), not light reflected off that path at any other face, and not
//! a dye's light, which the window draws but the trace does not carry. In a fluorescence
//! microscope the excitation's main path ends in the sample, so a camera behind the
//! emission filter gets no direct light, while the dye's light drawn from the sample
//! reaches it. This module says so, with where each source's direct light does go.

use optobench_scene::{Built, Owner, Scene, SceneTrace};
use optobench_trace::nonsequential::End;

/// How a share of one source's direct light ends.
#[derive(Debug, Clone, PartialEq)]
pub struct DirectEnd {
    /// The source's id.
    pub source: String,
    /// `detected`, `clipped`, `escaped`, `stopped`, `outside_curve` or
    /// `material_undefined`.
    pub end: &'static str,
    /// The item it ends at: the detector, the clipping item, the item whose curve it fell
    /// outside of, or for light that left the scene the last item it met (`None` when it
    /// met none).
    pub item: Option<String>,
    /// The power it ends with (W).
    pub power: f64,
    /// That over the power the source launched.
    pub share: f64,
}

/// The id of the item that owns face `face`.
fn item(scene: &Scene, built: &Built, face: usize) -> Option<String> {
    let owner = built.owners.get(built.system.faces.get(face)?.owner)?;
    Some(match *owner {
        Owner::Element(i) => scene.elements[i].id.clone(),
        Owner::Proxy(i) => scene.proxies[i].id.clone(),
        Owner::Detector(i) => scene.detectors[i].id.clone(),
        Owner::Solid(i) => scene.solids[i].id.clone(),
    })
}

/// Where every source's direct light ends, sources in scene order and each one's ends
/// from the most power down.
pub fn ends(scene: &Scene, built: &Built, traced: &SceneTrace) -> Vec<DirectEnd> {
    let owners = scene.launch_sources();
    let mut launched = vec![0.0; scene.sources.len()];
    for r in traced.records.iter().filter(|r| !r.child) {
        if let Some(&k) = owners.get(r.launch) {
            launched[k] += r.launched.power;
        }
    }
    let mut out: Vec<(usize, DirectEnd)> = Vec::new();
    for r in traced.records.iter().filter(|r| r.generation == 0) {
        let Some(&k) = owners.get(r.launch) else {
            continue;
        };
        let (end, face) = match &r.end {
            End::Detected { face, .. } => ("detected", Some(*face)),
            End::Clipped { face } => ("clipped", Some(*face)),
            End::Escaped => ("escaped", r.faces.last().copied()),
            End::Stopped => ("stopped", r.faces.last().copied()),
            End::OutsideCurve { face } => ("outside_curve", Some(*face)),
            End::MaterialUndefined { .. } => ("material_undefined", r.faces.last().copied()),
        };
        let item = face.and_then(|f| item(scene, built, f));
        let power = r.ray.power.max(0.0);
        match out
            .iter_mut()
            .find(|(s, e)| *s == k && e.end == end && e.item == item)
        {
            Some((_, e)) => e.power += power,
            None => out.push((
                k,
                DirectEnd {
                    source: scene.sources[k].id.clone(),
                    end,
                    item,
                    power,
                    share: 0.0,
                },
            )),
        }
    }
    for (k, e) in &mut out {
        e.share = if launched[*k] > 0.0 {
            e.power / launched[*k]
        } else {
            0.0
        };
    }
    out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.power.total_cmp(&a.1.power)));
    out.into_iter().map(|(_, e)| e).collect()
}

/// One end in words: "68 % leaves the scene after `coverslip`".
fn words(e: &DirectEnd) -> String {
    let what = match (e.end, e.item.as_deref()) {
        ("detected", Some(i)) => format!("reaches detector `{i}`"),
        ("clipped", Some(i)) => format!("is stopped at `{i}`"),
        ("escaped", Some(i)) => format!("leaves the scene after `{i}`"),
        ("escaped", None) => "leaves the scene at once".into(),
        ("stopped", Some(i)) => format!("is still bouncing after `{i}`"),
        ("outside_curve", Some(i)) => format!("is outside the curve of `{i}`"),
        ("material_undefined", Some(i)) => format!("meets an undefined material after `{i}`"),
        (end, _) => end.replace('_', " "),
    };
    format!("{} {what}", percent(e.share))
}

/// A share as a percentage, more digits when it is small.
fn percent(share: f64) -> String {
    let p = 100.0 * share;
    if p >= 1.0 || p == 0.0 {
        format!("{p:.0} %")
    } else {
        format!("{p:.1e} %")
    }
}

/// Where source `source`'s direct light ends, in words: its main ends, down to 1 % of the
/// launched power, at least one and at most three. `None` when it has none.
pub fn in_words(ends: &[DirectEnd], source: &str) -> Option<String> {
    let shown: Vec<String> = ends
        .iter()
        .filter(|e| e.source == source)
        .enumerate()
        .filter(|(i, e)| *i == 0 || e.share >= 0.01)
        .take(3)
        .map(|(_, e)| words(e))
        .collect();
    (!shown.is_empty()).then(|| shown.join(", "))
}

/// Why no direct light reaches detector `detector`, for an error or a hover: what the
/// direct light is, where each source's ends instead, and what reaches the detector
/// otherwise. `None` when direct light does reach it, or there is no such detector.
pub fn why_none(
    scene: &Scene,
    built: &Built,
    traced: &SceneTrace,
    detector: &str,
) -> Option<String> {
    let d = traced.detectors.iter().find(|d| d.id == detector)?;
    if d.direct_power > 0.0 {
        return None;
    }
    let dyes = !scene.fluorophores.is_empty();
    let mut text = format!(
        "no direct light reaches detector `{detector}`. Terms on a detector are measured on \
         the sources' direct light: their main paths (both ways at a beamsplitter), not light \
         reflected off them{}.",
        if dyes {
            ", and not a dye's light, which is drawn but not traced"
        } else {
            ""
        }
    );
    let ends = ends(scene, built, traced);
    for s in &scene.sources {
        if let Some(shown) = in_words(&ends, &s.id) {
            text.push_str(&format!(" The direct light of `{}`: {shown}.", s.id));
        }
    }
    let other = d.power - d.direct_power;
    if other > 0.0 {
        text.push_str(&format!(
            " {other:.2e} W reaches `{detector}`, all of it reflected off a main path."
        ));
    }
    if dyes {
        text.push_str(&format!(
            " To measure a term on a dye's light, give it `emission = \"{}\"` (in the window: \
             the term's light, under Properties).",
            scene.fluorophores[0].id
        ));
    }
    Some(text)
}
