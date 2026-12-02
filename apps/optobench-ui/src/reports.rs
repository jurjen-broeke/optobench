//! The M21 reports as tables (`illumination`, `leak`, `fluorescence`, `separation`,
//! `combinations`): what each says first, its warnings above.

use egui::{RichText, Ui};
use serde_json::Value;

use crate::theme::DARK;

/// A number as the tables show it: four significant digits, or a dash.
fn n(v: &Value) -> String {
    match v.as_f64() {
        None => "—".into(),
        Some(0.0) => "0".into(),
        Some(x) if (1e-3..1e5).contains(&x.abs()) => format!("{x:.4}"),
        Some(x) => format!("{x:.3e}"),
    }
}

/// A share as a percentage.
fn percent(v: &Value) -> String {
    v.as_f64()
        .map_or("—".into(), |x| format!("{:.2} %", 100.0 * x))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("?").to_owned()
}

fn head(ui: &mut Ui, cells: &[&str]) {
    for c in cells {
        ui.label(RichText::new(*c).color(DARK.text_dim).size(11.0));
    }
    ui.end_row();
}

fn row(ui: &mut Ui, cells: &[String]) {
    for c in cells {
        ui.label(c);
    }
    ui.end_row();
}

fn warnings(ui: &mut Ui, value: &Value) {
    for w in value["warnings"].as_array().into_iter().flatten() {
        ui.label(RichText::new(text(w)).color(DARK.warning));
    }
    if let Some(ideal) = value["ideal_filters"].as_array() {
        let ids: Vec<String> = ideal.iter().map(text).collect();
        ui.label(
            RichText::new(format!(
                "with ideal filters, not real parts: {}",
                ids.join(", ")
            ))
            .color(DARK.warning),
        );
    }
}

/// Draws a report; false for a command that has no table here.
pub fn show(ui: &mut Ui, command: &str, value: &Value) -> bool {
    let list = |key: &str| value[key].as_array().cloned().unwrap_or_default();
    match command {
        "illumination" => {
            warnings(ui, value);
            ui.label(format!("At `{}`", text(&value["detector"])));
            egui::Grid::new("illumination")
                .striped(true)
                .show(ui, |ui| {
                    head(
                        ui,
                        &[
                            "source",
                            "power W",
                            "of launched",
                            "mean nm",
                            "peak W/mm²",
                            "mean W/mm²",
                            "outside its filter",
                        ],
                    );
                    for s in list("sources") {
                        row(
                            ui,
                            &[
                                text(&s["source"]),
                                n(&s["power_w"]),
                                percent(&s["share_of_launched"]),
                                n(&s["mean_wavelength_nm"]),
                                n(&s["peak_irradiance_w_per_mm2"]),
                                n(&s["mean_irradiance_w_per_mm2"]),
                                percent(&s["exciter"]["share_outside"]),
                            ],
                        );
                    }
                });
            excitation(ui, &list("sources"));
            true
        }
        "leak" => {
            egui::Grid::new("leak").striped(true).show(ui, |ui| {
                head(
                    ui,
                    &[
                        "source",
                        "detector",
                        "leak W",
                        "leak OD",
                        "reflected OD",
                        "scattered OD",
                        "a bound",
                        "OD still needed",
                    ],
                );
                for s in list("sources") {
                    for d in s["detectors"].as_array().into_iter().flatten() {
                        let bound = d["reflected"]["od_is_lower_bound"] == true
                            || d["scattered"]["od_is_lower_bound"] == true;
                        row(
                            ui,
                            &[
                                text(&s["source"]),
                                text(&d["detector"]),
                                n(&d["leak_w"]),
                                n(&d["leak_od"]),
                                n(&d["reflected"]["od"]),
                                n(&d["scattered"]["od"]),
                                if bound {
                                    "OD at least".into()
                                } else {
                                    "".into()
                                },
                                n(&d["needed_od"]),
                            ],
                        );
                    }
                }
            });
            for s in list("sources") {
                for d in s["detectors"].as_array().into_iter().flatten() {
                    for way in ["reflected", "scattered"] {
                        let blocking: Vec<String> = d[way]["blocking"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .map(|b| {
                                format!("{} {} {}", text(&b["id"]), text(&b["by"]), n(&b["od"]))
                            })
                            .collect();
                        if !blocking.is_empty() {
                            ui.label(
                                RichText::new(format!(
                                    "{} on {}, {way}: {}",
                                    text(&s["source"]),
                                    text(&d["detector"]),
                                    blocking.join(" · ")
                                ))
                                .color(DARK.text_dim)
                                .size(11.0),
                            );
                        }
                    }
                }
            }
            true
        }
        "fluorescence" => {
            warnings(ui, value);
            egui::Grid::new("fluorescence")
                .striped(true)
                .show(ui, |ui| {
                    head(
                        ui,
                        &[
                            "detector",
                            "dye",
                            "signal /s",
                            "share",
                            "background /s",
                            "signal / background",
                            "signal / noise",
                        ],
                    );
                    for d in list("detectors") {
                        for f in d["fluorophores"].as_array().into_iter().flatten() {
                            row(
                                ui,
                                &[
                                    text(&d["detector"]),
                                    text(&f["fluorophore"]),
                                    n(&f["signal_per_s"]),
                                    percent(&f["share"]),
                                    n(&f["background_per_s"]),
                                    n(&f["signal_to_background"]),
                                    n(&f["signal_to_noise"]),
                                ],
                            );
                        }
                    }
                });
            egui::Grid::new("fluorescence-each")
                .striped(true)
                .show(ui, |ui| {
                    head(
                        ui,
                        &["source", "dye", "excited /s", "collected", "emitted /s"],
                    );
                    for f in list("fluorescence") {
                        row(
                            ui,
                            &[
                                text(&f["source"]),
                                text(&f["fluorophore"]),
                                n(&f["excitations_per_s"]),
                                percent(&f["collected_share"]),
                                n(&f["emitted"]["photons_per_s"]),
                            ],
                        );
                    }
                });
            true
        }
        "separation" => {
            warnings(ui, value);
            for p in list("paths") {
                ui.label(
                    RichText::new(format!("{} ({})", text(&p["id"]), text(&p["purpose"]))).strong(),
                );
                egui::Grid::new(format!("received-{}", text(&p["id"])))
                    .striped(true)
                    .show(ui, |ui| {
                        head(
                            ui,
                            &["depth mm", "power W", "spot radius mm", "W/mm²", "mean nm"],
                        );
                        for r in p["received"].as_array().into_iter().flatten() {
                            let radius = r["ray_radius_mm"]
                                .as_f64()
                                .unwrap_or(0.0)
                                .max(r["diffraction_radius_mm"].as_f64().unwrap_or(0.0));
                            row(
                                ui,
                                &[
                                    n(&r["depth_mm"]),
                                    n(&r["power_w"]),
                                    n(&serde_json::json!(radius)),
                                    n(&r["irradiance_w_per_mm2"]),
                                    n(&r["mean_wavelength_nm"]),
                                ],
                            );
                        }
                    });
                let mut said: Vec<String> = Vec::new();
                for a in p["actuators"].as_array().into_iter().flatten() {
                    said.push(format!(
                        "{} takes up {} ({} W){}",
                        text(&a["actuator"]),
                        percent(&a["share"]),
                        n(&a["power_w"]),
                        if a["share_outside"].as_f64().unwrap_or(0.0) > 0.0 {
                            format!(", {} beyond its spectrum", percent(&a["share_outside"]))
                        } else {
                            String::new()
                        }
                    ));
                }
                for f in p["fluorophores"].as_array().into_iter().flatten() {
                    let on: Vec<String> = f["detectors"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .map(|d| format!("{} {}/s", text(&d["detector"]), n(&d["per_s"])))
                        .collect();
                    said.push(format!(
                        "{} excited {}/s; on {}",
                        text(&f["fluorophore"]),
                        n(&f["excitations_per_s"]),
                        on.join(", ")
                    ));
                }
                for l in p["leak"].as_array().into_iter().flatten() {
                    said.push(format!(
                        "its own light on {}: {}/s",
                        text(&l["detector"]),
                        n(&l["per_s"])
                    ));
                }
                for s in said {
                    ui.label(RichText::new(s).size(11.5));
                }
            }
            true
        }
        "combinations" => {
            ui.label(format!("{} combinations", n(&value["count"])));
            let slots: Vec<String> = list("slots").iter().map(text).collect();
            egui::Grid::new("combinations")
                .striped(true)
                .show(ui, |ui| {
                    let mut cells: Vec<&str> = vec!["rank"];
                    cells.extend(slots.iter().map(String::as_str));
                    cells.extend(["goal", "keeps the limits"]);
                    head(ui, &cells);
                    for (k, c) in list("combinations").iter().enumerate() {
                        let mut cells = vec![(k + 1).to_string()];
                        cells.extend(slots.iter().map(|s| text(&c["choice"][s])));
                        cells.push(n(&c["goal"]));
                        cells.push(if c["kept"] == true {
                            "yes".into()
                        } else {
                            "no".into()
                        });
                        row(ui, &cells);
                    }
                });
            true
        }
        _ => false,
    }
}

/// The illumination's excitation rates, per source and dye.
fn excitation(ui: &mut Ui, sources: &[Value]) {
    let any = sources
        .iter()
        .any(|s| s["excitation"].as_array().is_some_and(|e| !e.is_empty()));
    if !any {
        return;
    }
    egui::Grid::new("illumination-rates")
        .striped(true)
        .show(ui, |ui| {
            head(
                ui,
                &[
                    "source",
                    "dye",
                    "peak rate /s",
                    "mean rate /s",
                    "rate × lifetime",
                ],
            );
            for s in sources {
                for e in s["excitation"].as_array().into_iter().flatten() {
                    row(
                        ui,
                        &[
                            text(&s["source"]),
                            text(&e["fluorophore"]),
                            n(&e["peak_rate_per_s"]),
                            n(&e["mean_rate_per_s"]),
                            n(&e["saturation"]),
                        ],
                    );
                }
            }
        });
}
