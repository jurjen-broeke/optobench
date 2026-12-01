//! Fluorophores from tables: delimited text or CSV with one or several columns of spectra, as
//! FPbase's website exports them (`wavelength,<name> ex,<name> em,…`) or a vendor's two-column
//! text files. Such tables are relative and hold no quantum yield or extinction coefficient:
//! those are the user's, with their source.

use crate::curves::cells;

/// A dye's spectra from tables, (µm, relative).
#[derive(Debug, Clone, PartialEq)]
pub struct Dye {
    /// Excitation, and the column it is from.
    pub excitation: Option<(Vec<(f64, f64)>, String)>,
    /// Emission, and the column it is from.
    pub emission: Option<(Vec<(f64, f64)>, String)>,
}

/// Which spectrum is wanted of a table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wanted {
    /// Excitation (a column `… ex`, else an absorption one, `… ab`).
    Excitation,
    /// Emission (a column `… em`).
    Emission,
}

/// What a column's last word says it is.
fn says(header: &str, words: &[&str]) -> bool {
    header
        .to_lowercase()
        .split_whitespace()
        .next_back()
        .is_some_and(|w| words.contains(&w))
}

fn number(cell: &str) -> Option<f64> {
    cell.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Reads one spectrum of a table. `column` names it; else, for `name` (the dye) or alone, the
/// column whose last word is `ex` (or `ab`, `abs`, `absorption` without one) or `em`; in a
/// table of two columns, its second. Several that fit are refused, named. Rows without a value are skipped,
/// negative values (noise) are 0, wavelengths above 100 are nm; zeros at the ends and points
/// on a straight line (to 1e-4 of the peak) are left out. Returns (µm, relative to the peak) and
/// the column's name.
pub fn read(
    text: &str,
    wanted: Wanted,
    column: Option<&str>,
    name: Option<&str>,
) -> Result<(Vec<(f64, f64)>, String), String> {
    let rows: Vec<Vec<String>> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(|l| cells(l.trim()))
        .collect();
    let numeric = |r: &Vec<String>| r.first().is_some_and(|c| number(c).is_some());
    let first = rows.iter().position(numeric).ok_or("no rows of numbers")?;
    let width = rows[first..]
        .iter()
        .filter(|r| numeric(r))
        .map(Vec::len)
        .max()
        .unwrap_or(0);
    let header = first
        .checked_sub(1)
        .map(|k| &rows[k])
        .filter(|h| h.len() == width && h[0].to_lowercase().contains("wavelength"));
    let (index, label) = match header {
        None if width == 2 => match column {
            None => (1, "its second column".to_owned()),
            Some(c) => return Err(format!("the table has no header to find `{c}` in")),
        },
        None => {
            return Err("the table has several columns and no header to tell them by".into());
        }
        Some(h) => {
            let listed = || h[1..].join("`, `");
            let fits: Vec<usize> = match column {
                Some(c) => (1..width)
                    .filter(|&k| h[k].eq_ignore_ascii_case(c))
                    .collect(),
                None => {
                    let own = |words: &[&str]| -> Vec<usize> {
                        (1..width)
                            .filter(|&k| says(&h[k], words))
                            .filter(|&k| {
                                name.is_none_or(|n| {
                                    h[k].to_lowercase().starts_with(&n.to_lowercase())
                                })
                            })
                            .collect()
                    };
                    match wanted {
                        Wanted::Emission => own(&["em", "emission"]),
                        Wanted::Excitation => {
                            let ex = own(&["ex", "excitation"]);
                            if ex.is_empty() {
                                own(&["ab", "abs", "absorption"])
                            } else {
                                ex
                            }
                        }
                    }
                }
            };
            match fits[..] {
                [one] => (one, h[one].clone()),
                [] if width == 2 && column.is_none() && name.is_none() => (1, h[1].clone()),
                [] => {
                    return Err(match column {
                        Some(c) => format!("no column `{c}`; there are `{}`", listed()),
                        None => format!("no such column; there are `{}`", listed()),
                    });
                }
                _ => {
                    return Err(format!(
                        "several columns fit (`{}`): name one, or the dye",
                        fits.iter()
                            .map(|&k| h[k].as_str())
                            .collect::<Vec<_>>()
                            .join("`, `")
                    ));
                }
            }
        }
    };
    let mut points: Vec<(f64, f64)> = rows[first..]
        .iter()
        .filter_map(|r| Some((number(r.first()?)?, number(r.get(index)?)?.max(0.0))))
        .filter(|p| p.0 > 0.0)
        .map(|(w, v)| (if w > 100.0 { w / 1000.0 } else { w }, v))
        .collect();
    points.sort_by(|a, b| a.0.total_cmp(&b.0));
    points.dedup_by(|b, a| (a.0 - b.0).abs() <= 1e-12);
    let peak = points.iter().map(|p| p.1).fold(0.0, f64::max);
    if points.len() < 2 || peak <= 0.0 {
        return Err(format!("`{label}` holds no spectrum"));
    }
    for p in &mut points {
        p.1 /= peak;
    }
    // The zeros beyond the ones next to the spectrum.
    let lit = |p: &(f64, f64)| p.1 > 0.0;
    let low = points.iter().position(lit).unwrap_or(0).saturating_sub(1);
    let high = points
        .iter()
        .rposition(lit)
        .map_or(points.len(), |k| (k + 2).min(points.len()));
    Ok((thinned(&points[low..high], 1e-4), label))
}

/// The points that keep every other one within `by` of the straight line between them.
fn thinned(points: &[(f64, f64)], by: f64) -> Vec<(f64, f64)> {
    let mut keep = vec![false; points.len()];
    let mut pending = vec![(0, points.len() - 1)];
    keep[0] = true;
    keep[points.len() - 1] = true;
    while let Some((a, b)) = pending.pop() {
        let ((w0, v0), (w1, v1)) = (points[a], points[b]);
        let worst = (a + 1..b)
            .map(|k| {
                let line = v0 + (v1 - v0) * (points[k].0 - w0) / (w1 - w0);
                (k, (points[k].1 - line).abs())
            })
            .max_by(|x, y| x.1.total_cmp(&y.1));
        if let Some((k, _)) = worst.filter(|w| w.1 > by) {
            keep[k] = true;
            pending.push((a, k));
            pending.push((k, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter(|(_, k)| *k)
        .map(|(p, _)| *p)
        .collect()
}

/// What the user adds to a table's spectra.
#[derive(Debug, Clone, PartialEq)]
pub struct Given<'a> {
    /// The entry's id.
    pub id: &'a str,
    /// Where the spectra and the numbers come from.
    pub source: &'a str,
    /// Quantum yield.
    pub quantum_yield: f64,
    /// Extinction coefficient at the excitation peak (L mol⁻¹ cm⁻¹).
    pub extinction: Option<f64>,
    /// Lifetime (ns).
    pub lifetime: Option<f64>,
}

impl Dye {
    /// A `[[fluorophore]]` entry for a design. Without an extinction coefficient the
    /// excitation spectrum is written as a comment, as it would not read without one.
    pub fn entry(&self, given: &Given) -> String {
        let text = |s: &str| toml::Value::String(s.to_owned()).to_string();
        let mut out = format!(
            "[[fluorophore]]\nid = {}\nsource = {}\nquantum_yield = {}\n",
            text(given.id),
            text(given.source),
            given.quantum_yield
        );
        if let Some(t) = given.lifetime {
            out.push_str(&format!("lifetime_ns = {t}\n"));
        }
        if let Some((excitation, _)) = &self.excitation {
            let table = crate::fpbase::table(excitation);
            match given.extinction {
                Some(e) => out.push_str(&format!(
                    "extinction_coefficient = {e}\nexcitation = {table}\n"
                )),
                None => {
                    out.push_str("# extinction_coefficient = …   # needed for `excitation`\n");
                    for line in format!("excitation = {table}").lines() {
                        out.push_str(&format!("# {line}\n"));
                    }
                }
            }
        }
        if let Some((emission, _)) = &self.emission {
            out.push_str(&format!("emission = {}\n", crate::fpbase::table(emission)));
        }
        out.push_str(
            "concentrations = [ ]      # e.g. { sample = \"S\", layer = 1, micromolar = 1.0 }\n",
        );
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = "wavelength,Dye (a) 2p,Dye (a) ex,Dye (a) em,Dye (b) ex,Dye (b) em,Dye (a) ab\r\n400,,0.2,,0.1,,0.3\r\n450,0.5,2.0,,0.5,0.2,0.6\r\n500,1,1.0,0.5,,0.4,0.1\r\n550,,,1.0,,0.1,\r\n";

    #[test]
    fn columns_are_found_by_name_and_never_guessed() {
        let get = |wanted, column, name| read(CSV, wanted, column, name);
        let (points, label) = get(Wanted::Excitation, None, Some("Dye (a)")).expect("read");
        assert_eq!(label, "Dye (a) ex");
        assert_eq!(points, [(0.4, 0.1), (0.45, 1.0), (0.5, 0.5)]);
        let (points, _) = get(Wanted::Emission, Some("dye (b) EM"), None).expect("read");
        assert_eq!(points, [(0.45, 0.5), (0.5, 1.0), (0.55, 0.25)]);
        let several = get(Wanted::Emission, None, None).expect_err("refused");
        assert!(
            several.contains("Dye (a) em") && several.contains("Dye (b) em"),
            "{several}"
        );
        let missing = get(Wanted::Emission, Some("x"), None).expect_err("refused");
        assert!(
            missing.contains("`x`") && missing.contains("Dye (a) 2p"),
            "{missing}"
        );
        // Absorption only where there is no excitation.
        let absorption = CSV.replace("Dye (a) ex", "Dye (a) other");
        let (_, label) =
            read(&absorption, Wanted::Excitation, None, Some("Dye (a)")).expect("read");
        assert_eq!(label, "Dye (a) ab");
    }

    #[test]
    fn plain_tables_lose_their_zeros_and_straight_parts() {
        // Title lines, tabs, zeros at both ends, a line of ten points and a negative value.
        let mut text = String::from("% A dye\r\n% Source: somewhere, else\r\n\r\n");
        for k in 0..100 {
            let v = if (40..=50).contains(&k) {
                f64::from(k - 40)
            } else {
                0.0
            };
            text.push_str(&format!("{}\t{v}\r\n", 400 + k));
        }
        text.push_str("500\t-0.1\r\n");
        let (points, _) = read(&text, Wanted::Emission, None, None).expect("read");
        assert_eq!(points, [(0.44, 0.0), (0.45, 1.0), (0.451, 0.0)]);
        assert!(read("nothing here", Wanted::Emission, None, None).is_err());
        assert!(read("400\t0\n500\t0\n", Wanted::Emission, None, None).is_err());
    }
}
